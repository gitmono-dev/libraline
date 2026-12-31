"""Collect locally installed Cargo notices for the macOS test bundle."""
import json
import pathlib
import subprocess
import sys

def cargo(*args):
    return subprocess.check_output(["cargo", *args, "--offline", "--locked"], text=True)

target = next(line.split()[1] for line in subprocess.check_output(
    ["rustc", "-vV"], text=True).splitlines() if line.startswith("host:"))
packages = json.loads(cargo("metadata", "--format-version=1", "--filter-platform", target))
roots = {(p["name"], "v" + p["version"]): p for p in packages["packages"]}
tree = cargo("tree", "-e", "normal", "--prefix", "none", "--target", target,
             "-p", "libraline-desktop", "-p", "libraline-mcp")
dependencies = sorted({tuple(row.split()[:2]) for row in tree.splitlines() if row.strip()})
dest = pathlib.Path(sys.argv[1])
notices = dest / "Notices"
notices.mkdir()
with (dest / "DEPENDENCIES.txt").open("w", encoding="utf-8") as out:
    for name, version in dependencies:
        p = roots[name, version]
        if p["source"] is None:
            continue
        license_id = p["license"] or p["license_file"]
        if not license_id:
            raise ValueError(name)
        print(name, version, license_id, file=out)
        base = pathlib.Path(p["manifest_path"]).parent
        for f in base.iterdir():
            if not f.name.lower().startswith(("license", "licence", "notice", "copying", "copyright", "unlicense")):
                continue
            if f.is_file() and not f.is_symlink():
                (notices / f"{name}-{version}-{f.name}.txt").write_bytes(f.read_bytes())
