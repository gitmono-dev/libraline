"""Offline macOS provider census. Only the fixture builder writes synthetic repos."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import tempfile

CASE = json.loads(Path(__file__).with_name("case.json").read_text())
PROFILE = """
(version 1)
(allow default)
(deny network*)
(deny file-read-data)
(allow file-read-data (literal "/") (literal (param "EXE")) (subpath "/System") (subpath "/usr") (subpath "/bin")
 (subpath "/dev") (subpath "/private/etc") (subpath (param "HOME"))
 (subpath (param "ROOT")))
(deny file-write*)
(allow file-write* (subpath (param "HOME")) (literal "/dev/null"))
(deny process-exec)
(allow process-exec (literal (param "EXE")))
"""


def digest(root):
    h = hashlib.sha256()
    for item in sorted(root.rglob("*")):
        meta = item.lstat()
        data = os.fsencode(os.readlink(item)) if item.is_symlink() else (
            item.read_bytes() if stat.S_ISREG(meta.st_mode) else b"")
        h.update(json.dumps([str(item.relative_to(root)), meta.st_mode,
                             hashlib.sha256(data).hexdigest()]).encode())
    return h.digest()


def run(root, home, tool, *args, build=False, failure=False, denied=False):
    exe = str(home / "bin/libra") if tool == "libra" else "/Applications/Xcode.app/Contents/Developer/usr/bin/git"
    profile = PROFILE
    if denied:
        profile += '(deny file-read-data (subpath (param "ROOT")))'
    if build:
        profile = '(version 1)(allow default)(deny network*)(deny file-write*)' \
                  '(allow file-write* (subpath (param "BASE")) (literal "/dev/null"))'
    env = dict(__CF_USER_TEXT_ENCODING=f"0x{os.getuid():X}:0:0", PATH=f"{home}/bin:/usr/bin:/bin", HOME=str(home), TMPDIR=str(home),
               LANG="en_US.UTF-8", GIT_CONFIG_NOSYSTEM="1", GIT_OPTIONAL_LOCKS="0",
               GIT_TERMINAL_PROMPT="0", GIT_NO_LAZY_FETCH="1")
    command = ["/usr/bin/sandbox-exec", "-D", f"EXE={exe}", "-D", f"ROOT={root}",
               "-D", f"HOME={home}", "-D", f"BASE={home.parent}", "-p", profile, exe]
    if tool == "libra" and args != ("--version",):
        command += ["--offline", "--json=compact"]
    p = subprocess.run(command + list(args), capture_output=True, cwd=root,
                       env=env, timeout=30 if build else 5)
    if not build:
        print(root.name, tool, args[0], "denied" if denied else "normal", "exit", p.returncode)
    if failure:
        assert p.returncode > 0, args[:2]
        return p.stderr
    if p.returncode:
        raise RuntimeError((tool, args[:2], p.returncode, p.stderr[:500]))
    if not build:
        assert not p.stderr, p.stderr[:300]
    if args == ("--version",):
        return p.stdout.splitlines()[0]
    if tool == "git":
        return p.stdout.strip()
    reply = json.loads(p.stdout)
    assert reply["ok"] and reply["exit_code"] == 0
    return reply["data"]


def classify(version):
    if version is None:
        return "missing"
    return "probe" if version == b"libra 0.30.812" else "unverified"


def build_pair(base):
    home = base / "scratch"
    (home / "bin").mkdir(parents=True)
    shutil.copy2(shutil.which("libra"), home / "bin/libra")
    assert classify(run(home, home, "libra", "--version")) == "probe"
    a, b, c = (base / name for name in "ABC")
    for root, tool in [(a, "libra"), (b, "git")]:
        root.mkdir()

        def setup(*args):
            return run(root, home, tool, *args, build=True)

        setup("init", "--object-format", "blake3" if tool == "libra" else "sha1")
        setup("config", "user.name", "Fixture")
        setup("config", "user.email", "test@example.invalid")
        for name in CASE["anchors"][root.name]:
            (root / "policy").write_text(name + "\n")
            setup("add", "policy")
            setup("commit", "-m", name)
    shutil.copytree(b, c)
    return home, a, b, c


def capture(a, home):
    session = CASE["capture"]["session"].split("__")[1]
    file = home / ".codex/sessions/2026/07/15" / f"rollout-2026-07-15T01-00-00-{session}.jsonl"
    file.parent.mkdir(parents=True)
    rows = [("session_meta", dict(id=session, cwd=str(a)))]
    for role, kind, msg in [("user", "input_text", "SYNTHETIC_PRIVATE"),
                            ("assistant", "output_text", "done")]:
        rows.append(("response_item", dict(type="message", role=role, id=role,
                                           content=[dict(type=kind, text=msg)])))
    rows.append(("session_end", dict(type="session_end", cwd=str(a))))
    file.write_text("".join(json.dumps(dict(type=k, timestamp=f"2026-07-15T01:00:0{i}Z",
                                            payload=v)) + "\n" for i, (k, v) in enumerate(rows)))
    result = run(a, home, "libra", "agent", "import", "--path", str(file),
                 "--agent", "codex", "--yes", build=True)
    assert result["results"][0]["checkpoints_written"] == CASE["capture"]["count"]
    file.unlink()


def current_page(page):
    return (isinstance(page, dict) and type(page.get("schema_version")) is int
            and page["schema_version"] == 1 and "next_cursor" in page
            and isinstance(page.get("checkpoints"), list))


def compare(root, before):
    after = digest(root)
    print(root.name, "before", before.hex(), "after", after.hex())
    assert before == after


def verify(base):
    home, a, b, c = build_pair(base)
    clean = digest(a)
    err = run(a, home, "libra", "agent", "session", "list", failure=True)
    assert b"LBR-IO-001" in err, err[:250]
    compare(a, clean)
    print("no capture: read refused, unchanged")
    capture(a, home)
    before = [digest(x) for x in (a, b, c)]

    def read(*args):
        return run(a, home, "libra", *args)

    try:
        assert b"LBR-CLI-001" in run(a, home, "libra", "facts", "describe", failure=True)
        run(a, home, "libra", "log", "-1", denied=True, failure=True)
        denied = run(a, home, "libra", "config", "get", "libra.repoid", failure=True)
        assert b"maintenance.lock" in denied, denied[:500]
        identity = read("config", "--default", "", "libra.repoid")
        assert identity["scope"] == "local" and not identity["default_applied"] and identity["value"]
        assert read("rev-parse", "--show-object-format")["value"] == "blake3"
        status = read("status")
        assert status["complete"] and status["is_clean"] or (not status["complete"] and status["io_blocked"])
        print("status complete:", status["complete"])
        commits = read("log", "-2")["commits"]
        new, old = [x["hash"] for x in commits]
        assert commits[0]["parents"] == [old] and read("show", new)["hash"] == new
        assert read("diff", old, new)["files"][0]["hunks"][0]["lines"] == ["-first", "+second"]
        print("Libra: identity, history, fixed commit and diff")
        cap = CASE["capture"]
        session = read("agent", "session", "show", cap["session"])
        assert session["state"] == cap["state"]
        listing = read("agent", "checkpoint", "list", "--limit", "100")
        assert current_page(listing)
        assert not current_page(dict(listing, schema_version=0))
        assert not current_page({"checkpoints": listing["checkpoints"]})
        print("legacy checkpoint envelopes refused")
        cp, = listing["checkpoints"]
        assert cp["session_id"] == session["session_id"] == cap["session"]
        assert cp["parent_commit"] == new and cp["scope"] == cap["scope"]
        assert cp["checkpoint_id"] == session["summary"]["as_of_checkpoint"]
        assert "SYNTHETIC_PRIVATE" not in json.dumps([session, listing])
        print("Libra: one stopped session, one linked checkpoint, exact parent")
        head = run(b, home, "git", "rev-parse", "HEAD")
        assert head == run(c, home, "git", "rev-parse", "HEAD")
        assert b"policy" in run(b, home, "git", "diff-tree", "--no-ext-diff",
                                "--no-textconv", "-r", "-z", "HEAD~1", "HEAD")
        print("Git: distinct roots, equal IDs, fixed diff")
    finally:
        for root, expected in zip((a, b, c), before):
            compare(root, expected)
        print("all three manifests unchanged")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("requires assertions")
    # Missing/old installations are synthetic negative controls, never executable.
    assert classify(shutil.which("libra", path="/dev/null")) == "missing"
    assert classify(b"libra 0.29.0") == "unverified"
    with tempfile.TemporaryDirectory(prefix="ll34-probe-", dir="/private/tmp") as d:
        verify(Path(d))
