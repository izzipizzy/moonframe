"""Run the upstream tests against GPUI's locked test-support artifacts."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys

base = Path(sys.argv[1]).resolve()
search = set()
libs = []
for line in (base / "artifacts.jsonl").read_text().splitlines():
    record = json.loads(line)
    if record["reason"] == "compiler-artifact":
        for file in record["filenames"]:
            if file.endswith((".rlib", ".dylib", ".so")):
                search.add("dependency=" + str(Path(file).parent))
            if record["target"]["name"] == "gpui" and file.endswith(".rlib"):
                assert Path(record["target"]["src_path"]).resolve().is_relative_to(base)
                assert "test-support" in record["features"]
                libs.append(file)
    if record["reason"] == "build-script-executed":
        search.update(record["linked_paths"])
lib, = libs
from cases import tests

source = tests()
arm = sys.argv[2]
if arm == "revised":
    replacement, = (base / "rlib").glob("libgpui*.rlib")
    lib = str(replacement)
else:
    assert arm == "control"
test = base / "listener_press.rs"
test.write_text(source.replace("window.handle_a11y_action(", "window.probe_action(")
               .replace("window.a11y.debug.last_tree_update.clone().unwrap()", "window.probe_tree()"))
binary = base / arm.replace("revised", "new-press")
cmd = ["rustc", "--edition=2024", "--test", str(test), "-o", str(binary),
       "--extern", "gpui=" + lib, "-Clinker=" + str(Path("scripts/explorer/presentation/clang").resolve())]
for path in sorted(search):
    cmd.extend(["-L", path])
status = subprocess.run(cmd).returncode
if status:
    sys.exit(status)
for path in [Path(lib), test, binary]:
    print(path.name, hashlib.sha256(path.read_bytes()).hexdigest())
