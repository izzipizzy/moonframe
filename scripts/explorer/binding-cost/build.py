"""Isolated optimized GPUI 0.3.0 and harness, with Cargo's cached graph."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

here = Path(__file__).resolve().parent
cache, base = (Path(p).resolve() for p in sys.argv[1:3])
arm, mode = sys.argv[3:]
assert arm in ("stock", "revised")
original, = (Path.home() / ".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")
patch = here.parent / "gesture-bindings/gpui.patch"
argfile, artifacts = cache / "args.json", cache / "artifacts.jsonl"
args, env = json.loads(argfile.read_text())
folder = base / arm
src = folder / "gpui"
flags = ["-C", "opt-level=3", "-C", "debug-assertions=no"]


def record(path):
    print(path.name, hashlib.sha256(path.read_bytes()).hexdigest(), flush=True)


if mode == "library":
    shutil.copytree(original, src)
    if arm == "revised":
        (src / "src/elements/div").mkdir(exist_ok=True)
        with patch.open() as stream:
            subprocess.run(["patch", "-F0", "-p1"], cwd=src, stdin=stream, check=True)
    for path in (argfile, artifacts, patch, src / "src/elements/div.rs"):
        record(path)
    args[args.index("--out-dir")+1] = str(folder)
    args[args.index("--edition=2024")+1] = str(src / "src/gpui.rs")
    args = [a for a in args if not a.startswith(("--error-format=", "--json="))]
    env["CARGO_MANIFEST_DIR"] = str(src)
    code = subprocess.run(args + flags, env={**os.environ, **env}).returncode
    if code:
        sys.exit(code)
    lib, = folder.glob("libgpui-*.rlib")
    record(lib)
elif mode == "tests":
    search = set()
    lib, = folder.glob("libgpui-*.rlib")
    for line in artifacts.read_text().splitlines():
        item = json.loads(line)
        if item["reason"] == "compiler-artifact":
            for name in item["filenames"]:
                path = Path(name)
                if path.suffix in (".rlib", ".so", ".dylib"):
                    search.add("dependency=" + str(path.parent))
        if item["reason"] == "build-script-executed":
            search.update(item["linked_paths"])
    test = here / "dense.rs"
    exe = folder / "dense"
    command = [args[0], "--edition=2024", str(test), "--test", "--extern", "gpui="+str(lib),
               "-o", str(exe), "-C", "linker="+str(here.parent / "presentation/clang"), *flags]
    for path in sorted(search):
        command.extend(["-L", path])
    code = subprocess.run(command).returncode
    if code:
        sys.exit(code)
    for path in (test, lib, exe):
        record(path)
else:
    sys.exit("expected library or tests")
