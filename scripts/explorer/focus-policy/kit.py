"""Recompile the pinned gpui-base against only a substituted GPUI rlib."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

base = Path(sys.argv[1]).resolve()
paths = set()
libs = {}
for line in (base/"artifacts.jsonl").read_text().splitlines():
    data = json.loads(line)
    if data["reason"] == "build-script-executed":
        paths.update(data["linked_paths"])
    if data["reason"] != "compiler-artifact":
        continue
    name = data["target"]["name"]
    for path in map(Path, data["filenames"]):
        if path.suffix not in {".rlib",".dylib",".so"}:
            continue
        paths.add("dependency="+str(path.parent))
        if name == "gpui_base":
            kit = path
            src = Path(data["target"]["src_path"])
            features = data["features"]
        fp = path.parent.parent / "fingerprint" / ("lib-" + name)
        if fp.exists():
            libs[(name, int.from_bytes(bytes.fromhex(fp.read_text().strip()),"little"))] = path

info = json.loads((kit.parent.parent/"fingerprint/lib-gpui_base.json").read_text())
command = ["rustc", "--edition=2024", "--crate-type=lib", "--crate-name=gpui_base",
           str(src), "--out-dir", str(base), "-Cmetadata=focus_policy"]
for f in features:
    command += ["--cfg", 'feature="'+f+'"']
for _, name, _, num in info["deps"]:
    path = libs[name,num]
    if name == "gpui":
        path, = (base/"rlib").glob("libgpui-*.rlib")
    command += ["--extern",name+"="+str(path)]
for path in sorted(paths):
    command += ["-L",path]
env = dict(os.environ,CARGO_MANIFEST_DIR=str(src.parent.parent),CARGO_PKG_VERSION="0.13.0",CARGO_PKG_NAME="gpui-base")
result = subprocess.run(command,env=env)
if result.returncode:
    sys.exit(result.returncode)
for path in (src.parent/"button.rs",base/"libgpui_base.rlib"):
    print(path.name,hashlib.sha256(path.read_bytes()).hexdigest())
