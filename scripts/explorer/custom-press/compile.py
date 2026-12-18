"""Reuse Cargo's exact dependency graph, changing only source and output directories."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

base = Path(sys.argv[1]).resolve()
src = base / "revised"
out = base / "rlib"
out.mkdir(exist_ok=True)
args, env = json.loads((base / "args.json").read_text())
args[args.index("--out-dir")+1] = str(out)
args[args.index("--edition=2024")+1] = str(src / "src/gpui.rs")
args = [a for a in args if not a.startswith(("--error-format=", "--json="))]
env["CARGO_MANIFEST_DIR"] = str(src)
status = subprocess.run(args, env={**os.environ, **env}).returncode
if status:
    sys.exit(status)
lib, = out.glob("libgpui*.rlib")
print(lib.name, hashlib.sha256(lib.read_bytes()).hexdigest())

