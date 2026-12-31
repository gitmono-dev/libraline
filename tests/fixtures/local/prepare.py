"""Offline LL-47 controller. Only the Git fixture builder is enabled without U."""
import json
import os
import select
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

import score

GIT = Path("/Applications/Xcode.app/Contents/Developer/usr/bin/git")
GIT_SHA = "5a2701e55d3e440d1dea1ede8a5444eebdcd238fc620f205fe2b7b43269ddc65"
# Set only in a reviewed U integration. No path to an existing repository as input.
SEEDER_SHA = None


def environment(root):
    home = str(root / "home")
    return dict(HOME=home, TMPDIR=home, CFFIXED_USER_HOME=home, PATH="/usr/bin:/bin",
                GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL="/dev/null", GIT_ALLOW_PROTOCOL="",
                GIT_AUTHOR_DATE="2020-01-01T00:00:00Z", GIT_COMMITTER_DATE="2020-01-01T00:00:00Z")


def git_seed(root):
    score.require(score.digest(GIT.read_bytes()) == GIT_SHA, "unapproved Git")
    (root / "home").mkdir(mode=0o700)
    b = root / "B"
    b.mkdir()

    def git(*args):
        return subprocess.check_output(["/usr/bin/sandbox-exec", "-p",
                                        "(version 1)(allow default)(deny network*)",
                                        GIT, "-c", "core.hooksPath=/dev/null",
                                        "-c", "user.name=Synthetic", "-c", "user.email=s@example.invalid",
                                        *args], cwd=b, env=environment(root), timeout=10).decode().strip()

    git("init", "-q", "--object-format=sha1", "-b", "main", "--template=")
    # The reader requires an ordinary, self-contained objects/info directory.
    (b / ".git/objects/info").mkdir(exist_ok=True)
    ids = []
    for version in ("first", "second"):
        (b / "policy").write_text(version + "\n")
        git("add", "policy")
        git("commit", "-q", "-m", version)
        ids.append(git("rev-parse", "HEAD"))
    shutil.copytree(b, root / "C")
    return ids


def manifest(root):
    items = []
    for role in "ABC":
        source = root / role
        score.require(source.is_dir(), "missing source")
        for p in [source, *sorted(source.rglob("*"))]:
            st = p.lstat()
            score.require(not p.is_symlink() and (p.is_dir() or
                          (p.is_file() and st.st_nlink == 1)), "unexpected fixture layout")
            items.append((str(p.relative_to(root)), st.st_mode, st.st_ino, st.st_nlink,
                          st.st_mtime_ns, st.st_ctime_ns, score.digest(p.read_bytes()) if p.is_file() else ""))
    return score.digest(json.dumps(items).encode())


def prepare(root, seeder):
    before, after = git_seed(root)
    score.require(SEEDER_SHA and score.digest(seeder.read_bytes()) == SEEDER_SHA, "U unavailable")
    # Future approved builder creates only A in the new scratch directory.
    data = subprocess.check_output(["/usr/bin/sandbox-exec", "-p",
                                    "(version 1)(allow default)(deny network*)", seeder, "A"],
                                   cwd=root, env=environment(root), timeout=30)
    base, tip = json.loads(data)
    (root / "scope").write_bytes(b"LL47 synthetic only")
    return dict(environment(root), LL47_ROOT=str(root), LL47_A=str(root / "A"),
                LL_GIT_FIXTURE=str(root / "B"), LL_OTHER=str(root / "C"),
                LL_BASE=base, LL_TIP=tip, LL_GIT_BASE=before, LL_GIT_TIP=after)


def stop(child):
    try:
        os.killpg(child.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    child.wait()


def receive(child, key):
    deadline = time.monotonic() + 120
    child.stdin.write(("/".join(map(str, key)) + "\n").encode())
    child.stdin.flush()
    buf = b""
    while True:
        left = deadline - time.monotonic()
        score.require(left > 0 and select.select([child.stdout], [], [], left)[0], "timeout")
        chunk = os.read(child.stdout.fileno(), 8192)
        score.require(chunk and len(buf) < 65536, "worker failed or output overflow")
        buf += chunk
        while b"\n" in buf:
            line, buf = buf.split(b"\n", 1)
            if line.startswith(b"LL47 "):
                row = json.loads(line[5:])
                score.check(row, key)
                return row


def trial(config, output):
    score.verified_case()
    score.require(SEEDER_SHA is not None, "blocked: no approved synthetic redb builder")
    output.mkdir(mode=0o700)
    rows = []
    with (output / "events.jsonl").open("xb") as log:
        for batch in range(3):
            with ExitStack() as stack:
                lanes = {}
                for lane in "FON":
                    root = Path(stack.enter_context(tempfile.TemporaryDirectory())).resolve()
                    env = prepare(root, Path(config["seeder"]).resolve(strict=True))
                    files = config["O" if lane == "O" else "N"]
                    for name in ("test", "bridge"):
                        path = Path(files[name]).resolve(strict=True)
                        score.require(score.digest(path.read_bytes()) == files[name + "_sha256"],
                                      "build drift")
                    env.update(LL47_BRIDGE=str(Path(files["bridge"]).resolve()),
                               LL47_BATCH=str(batch), LL47_LANE=lane)
                    seal = manifest(root)
                    child = subprocess.Popen([str(Path(files["test"]).resolve()), "--ignored",
                                              "--exact", "ll47_pairs", "--nocapture", "--format=terse"],
                                             cwd=root, env=env, stdin=subprocess.PIPE,
                                             stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                             start_new_session=True)
                    stack.callback(stop, child)
                    lanes[lane] = child, root, seal
                for key in score.order():
                    if key[0] != batch:
                        continue
                    child, root, seal = lanes[key[-1]]
                    try:
                        row = receive(child, key)
                        score.require(manifest(root) == seal, "source changed")
                    except Exception:
                        log.write(json.dumps({"failed": key, "denominator": 81}).encode() + b"\n")
                        raise
                    log.write(json.dumps(row).encode() + b"\n")
                    log.flush()
                    rows.append(row)
                for child, root, seal in lanes.values():
                    score.require(child.wait(timeout=15) == 0 and manifest(root) == seal,
                                  "failed cleanup")
    print(score.score(rows))
    (output / "pairs.csv").write_bytes(score.render(rows))
    print("events SHA256", score.digest((output / "events.jsonl").read_bytes()))


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            first, second = git_seed(root)
            (root / "A").mkdir()
            seal = manifest(root)
            score.require(first != second and (root / "B/.git/refs/heads/main").read_text()
                          == (root / "C/.git/refs/heads/main").read_text(), "seed mismatch")
            (root / "C/policy").write_text("changed")
            score.require(manifest(root) != seal, "missed change")
            print("Git B/C and manifest passed, no U run")
    else:
        _, config_path, out = sys.argv
        trial(json.loads(Path(config_path).read_bytes()), Path(out))
