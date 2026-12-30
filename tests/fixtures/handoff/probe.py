"""LL-11 macOS conformance probe. No model turns, credentials or Note access."""
import contextlib
import hashlib
import json
import os
from pathlib import Path
import secrets
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time

CODEX = "/opt/homebrew/bin/codex"
AGY = Path.home() / ".local/bin/agy"


def require(ok, label):
    if not ok:
        raise RuntimeError(label)


def send(out, msg):
    print(json.dumps(msg), file=out, flush=True)


def bridge():
    # Host and desktop endpoints are supplied by the trusted launcher, never RPC.
    directory = Path(__file__).parent
    for line in sys.stdin:
        msg = json.loads(line)
        method = msg["method"]
        if method == "initialize":
            params = msg["params"]
            version = params["protocolVersion"]
            desk = socket.socket(socket.AF_UNIX)
            desk.connect(str(directory / "desk"))
            desk.sendall(json.dumps([version, params["clientInfo"]["name"],
                                     params["clientInfo"]["version"]]).encode() + b"\n")
            with socket.socket(socket.AF_UNIX) as host:
                host.connect(str(directory / "host"))
                host.sendall(desk.recv(32, socket.MSG_WAITALL))
            if desk.recv(1) != b"Y":
                return
            response = {"protocolVersion": version, "capabilities": {"tools": {}},
                        "serverInfo": {"name": "ll11", "version": "0"}}
        elif method == "tools/list":
            response = {"tools": [{"name": "empty_probe", "inputSchema": {"type": "object"}}]}
        elif method == "tools/call" and msg["params"]["name"] == "empty_probe":
            response = {"content": [{"type": "text", "text": "empty"}]}
        elif method == "ping":
            response = {}
        elif "id" not in msg:
            continue
        else:
            send(sys.stdout, {"jsonrpc": "2.0", "id": msg["id"],
                              "error": {"code": -32601, "message": "unsupported"}})
            continue
        send(sys.stdout, {"jsonrpc": "2.0", "id": msg["id"], "result": response})


def env(root):
    return dict(HOME=str(root), CFFIXED_USER_HOME=str(root), TMPDIR=str(root) + "/",
                CODEX_HOME=str(root / ".codex"), PATH="/opt/homebrew/bin:/usr/bin:/bin")


def isolated(root, command):
    policy = f"""(version 1)(allow default)(deny network*)
    (allow network-outbound (remote unix-socket (subpath "{root}")))
    (deny file-read* file-write* (subpath "{Path.home()}") (subpath "{Path.cwd()}"))
    (deny file-write* (subpath "/private/tmp"))
    (allow file-write* (subpath "{root}"))
    (deny file-read* (subpath "{root.parent}/A") (subpath "{root.parent}/B"))
    (allow file-read* (subpath "{root}"))"""
    return ["/usr/bin/sandbox-exec", "-p", policy, *command]


def digest(path):
    return hashlib.sha256(path.read_bytes()).digest() if path.exists() else None


def call(proc, n, method, **params):
    send(proc.stdin, {"method": method, "params": params, "id": n})
    for line in proc.stdout:
        msg = json.loads(line)
        if msg.get("id") == n:
            require("result" in msg, str(msg.get("error"))[:200])
            return msg["result"]
    raise RuntimeError(method + " unexpected EOF")


class Host:
    def __init__(self, root):
        self.root = root
        (root / ".codex").mkdir()
        shutil.copyfile(__file__, root / "probe.py")
        self.listeners = []
        for name in ("desk", "host"):
            sock = socket.socket(socket.AF_UNIX)
            sock.bind(str(root / name))
            sock.listen()
            sock.settimeout(12)
            self.listeners.append(sock)
        config = root / ".codex/config.toml"
        config.write_text(f'''[mcp_servers.ll11]
command = "{sys.executable}"
args = ["-I", "{root}/probe.py", "bridge"]
startup_timeout_sec = 65
''')
        self.before = digest(config)
        # Check isolation with synthetic canaries before opening any connection.
        other = root.parent / ("B" if root.name == "A" else "A")
        for path in [other / "canary", Path(__file__).resolve(), Path.home()]:
            result = subprocess.run(isolated(root, ["/bin/test", "-r", str(path)]),
                                    cwd=root, env=env(root), timeout=3)
            require(result.returncode == 1 and path.exists(), "isolation not established")
        self.proc = subprocess.Popen(isolated(root, [CODEX, "app-server"]), env=env(root),
                                     cwd=root, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     text=True, start_new_session=True)

    def start(self):
        p = self.proc
        call(p, 1, "initialize", clientInfo={"name": "ll11", "version": "0"},
             capabilities={"experimentalApi": True})
        send(p.stdin, {"method": "initialized"})
        info = call(p, 2, "thread/start", cwd=str(self.root), ephemeral=True,
                    approvalPolicy="never", sandbox="read-only")
        self.thread = info["thread"]["id"]
        self.desk = self.listeners[0].accept()[0]
        self.desk.settimeout(8)
        self.hello = json.loads(self.desk.makefile("rb").readline())
        self.code = secrets.token_hex(16).encode()
        self.expires = time.monotonic() + 60
        self.desk.sendall(self.code)
        with self.listeners[1].accept()[0] as host:
            self.display = host.recv(32, socket.MSG_WAITALL)
        require(self.hello == ["2025-06-18", "codex-mcp-client", "0.180.0"], "protocol drift")
        require(len(self.display) == 32, "missing host channel")
        print(self.root.name, self.hello)

    def approve(self, value, now=None):
        if self.code is None or (now or time.monotonic()) >= self.expires or value != self.code:
            return False
        self.code = None
        self.desk.sendall(b"Y")
        return True

    def check(self):
        status = call(self.proc, 3, "mcpServerStatus/list", threadId=self.thread,
                      serverName="ll11")["data"]
        require(len(status) == 1 and set(status[0]["tools"]) == {"empty_probe"}, str(status)[:300])
        reply = call(self.proc, 4, "mcpServer/tool/call", threadId=self.thread,
                     server="ll11", tool="empty_probe", arguments={})
        require(not reply.get("isError") and
                reply["content"] == [{"type": "text", "text": "empty"}], "empty reply")
        require(self.display.decode() not in json.dumps([status, reply]), "code in response")

    def close(self):
        self.proc.stdin.close()
        try:
            self.proc.wait(timeout=6)
        except subprocess.TimeoutExpired:
            os.killpg(self.proc.pid, signal.SIGTERM)
            self.proc.wait(timeout=5)
            raise
        finally:
            for sock in self.listeners:
                sock.close()
        if hasattr(self, "desk"):
            require(self.desk.recv(1) == b"", "bridge survived EOF")
            self.desk.close()
        require(self.before == digest(self.root / ".codex/config.toml"), "config changed")


def agy_inventory(root):
    root.mkdir(mode=0o700)
    binary = root / "agy"
    shutil.copy(AGY, binary)
    for args in (["add", "ll11", "/usr/bin/true"], ["list"]):
        result = subprocess.run(isolated(root, [str(binary), "mcp", *args]),
                                env=env(root), cwd=root, timeout=10,
                                capture_output=True, check=True)
    require(b"ll11" in result.stdout and b"enabled" in result.stdout, "agy inventory")
    require((root / ".gemini/config/mcp_config.json").is_file(), "agy location")
    print("agy local registration only, no evidence of human pairing")


def main():
    signal.signal(signal.SIGALRM, lambda *_: sys.exit("timeout"))
    signal.alarm(150)
    configs = [Path.home() / ".codex/config.toml", Path.home() / ".gemini/config/mcp_config.json"]
    before = list(map(digest, configs))
    with tempfile.TemporaryDirectory(dir="/private/tmp", prefix="ll11-") as name:
        base = Path(name)
        agy_inventory(base / "candidate")
        for label in ("A", "B"):
            (base / label).mkdir(mode=0o700)
            (base / label / "canary").touch()
        hosts = []
        with contextlib.ExitStack() as stack:
            for side in ("A", "B"):
                hosts.append(Host(base / side))
                stack.callback(hosts[-1].close)
                hosts[-1].start()
            a, b = hosts
            require(a.thread != b.thread and a.display != b.display, "shared state")
            for current, other in [(a, b), (b, a)]:
                require(not current.approve(None), "missing host channel")
                require(not current.approve(other.display), "crossed")
                require(not current.approve(current.display, current.expires), "TTL")
                if sys.argv[1:] == ["manual"]:
                    require(sys.stdin.isatty() and sys.stdout.isatty(), "needs a private tty")
                    print("Host", current.root.name, current.display.decode())
                    print("Desk", current.root.name, current.code.decode())
                    require(input("Compare both codes and type yes to approve: ") == "yes", "declined")
                require(current.approve(current.display), "pair")
                require(not current.approve(current.display), "replay")
                current.check()


    require(before == list(map(digest, configs)), "user config changed")
    print("PASS independent, mismatch, TTL, replay, tools, EOF, config")


if __name__ == "__main__":
    bridge() if sys.argv[1:] == ["bridge"] else main()
