"""Link a new fixture against the two previously measured GPUI and macOS builds."""
from pathlib import Path
import hashlib
import json
import subprocess
import sys

here = Path(__file__).resolve().parent
custom, overlap, out = [Path(s).resolve() for s in sys.argv[1:4]]
arm, task = sys.argv[4:]
assert arm in ("custom", "revised") and task in ("app", "tests", "kit", "lifecycle", "drag")
platform = overlap / ("custom" if arm == "custom" else "after")
gpui, = ((custom if arm == "custom" else overlap) / "rlib").glob("libgpui*.rlib")
search = {"dependency=" + str(platform)}
artifacts = {}
for line in (overlap / "artifacts.jsonl").read_text().splitlines():
    msg = json.loads(line)
    if msg["reason"] == "compiler-artifact":
        for name in msg["filenames"]:
            if name.endswith((".rlib", ".dylib", ".so")):
                artifacts[Path(name).name] = Path(name)
                search.add("dependency=" + str(Path(name).parent))
    if msg["reason"] == "build-script-executed":
        search.update(msg["linked_paths"])
out.mkdir(exist_ok=True)
binary = out / (arm if task == "app" else arm + "-tests")
src = here / "main.rs"
deps = sorted(platform.glob("libgpui_platform*.rlib"))
if task in ("lifecycle", "drag"):
    src = here / (task + ".rs")
    binary = out / (task + "-tests")
    deps = []
if task == "kit":
    kit = overlap / "libgpui_base.rlib"
    if not kit.is_file():
        gpui = artifacts[gpui.name]
        kit, = [p for n,p in artifacts.items() if n.startswith("libgpui_base-") and n.endswith(".rlib")]
    src = here / "kit.rs"
    binary = out / "kit-tests"
    deps = [kit]
command = ["rustc","--edition=2024",str(src),"-o",str(binary),"--extern","gpui="+str(gpui),
           "-C","linker="+str(here.parent / "presentation/clang")]
if task == "kit":
    command.extend(["--test", "--extern", "gpui_base="+str(kit)])
elif task in ("tests", "lifecycle", "drag"):
    command.append("--test")
else:
    command.extend(["--extern","gpui_platform="+str(platform / "libgpui_platform.rlib")])
for path in sorted(search):
    command.extend(["-L",path])
status = subprocess.run(command).returncode
if status:
    sys.exit(status)
for path in [gpui, *deps, src, *([here/"tests.rs"] if task == "tests" else []), binary]:
    print(path.name,hashlib.sha256(path.read_bytes()).hexdigest())
