"""Direct rustc relink with Cargo's pinned dependency paths and artifact names."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys

here = Path(__file__).resolve().parent
base = Path(sys.argv[1]).resolve()
arm = sys.argv[2]
assert arm in ("stock", "prior", "initial", "revised", "clean")
search = set()
gp, = (base / "prior/rlib").glob("libgpui-*.rlib")
for line in (base / "prior/artifacts.jsonl").read_text().splitlines():
    item = json.loads(line)
    if item["reason"] == "compiler-artifact":
        for filename in item["filenames"]:
            path = Path(filename)
            if path.suffix in (".rlib", ".so", ".dylib"):
                search.add("dependency=" + str(path.parent))
                if arm == "stock" and path.name == gp.name:
                    gp = path
    if item["reason"] == "build-script-executed":
        search.update(item["linked_paths"])
if arm == "stock":
    assert not gp.is_relative_to(base)
else:
    gp = base / arm / "rlib" / gp.name
src = here / "bindings.rs"
exe = base / (arm + "-tests")
command = [
    "rustc", "--edition=2024", str(src), "--test", "--extern", "gpui=" + str(gp),
    "-o", str(exe), "-C", "linker=" + str(here.parent / "presentation/clang"),
]
for path in sorted(search):
    command.extend(["-L", path])
result = subprocess.run(command)
if result.returncode:
    sys.exit(result.returncode)
for path in (src, gp, exe):
    print(path.name, hashlib.sha256(path.read_bytes()).hexdigest())
