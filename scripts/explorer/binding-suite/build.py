"""Reuse the existing test-support graph. Put all output in private directories."""
import json
import os
from pathlib import Path
import subprocess
import sys

cache, root = (Path(p).resolve() for p in sys.argv[1:3])
arm, target = sys.argv[3:]
folder = root / arm
src = folder / "crates/gpui"
linker = Path(__file__).resolve().parents[1] / "presentation/clang"
args, env = json.loads((cache / "args.json").read_text())
env["CARGO_MANIFEST_DIR"] = str(src)
assert args[1:4] == ["--crate-name", "gpui", "--edition=2024"]
assert 'feature="test-support"' in args
args[4] = "src/gpui.rs"
args[args.index("--out-dir") + 1] = str(folder)
kind = args.index("--crate-type")
assert args[kind + 1] == "lib"
del args[kind:kind + 2]
suffix = args.index("--out-dir") - 1
assert args[suffix].startswith("extra-filename=") and args[suffix - 1] == "-C"
del args[suffix - 1:suffix + 1]
args = [s.replace(".rmeta", ".rlib") for s in args
        if not s.startswith(("--error-format", "--json", "--emit"))]
if arm.startswith("fixed"):
    args.extend(["-C", "codegen-units=2"])
if target == "lib":
    args.extend(["--test", "-C", f"linker={linker}"])
elif target == "rlib":
    args.extend(["--crate-type", "lib"])
else:
    raise ValueError(target)
with (folder / f"{target}.build").open("wb") as log:
    result = subprocess.run(args, cwd=src, env={**os.environ, **env},
                            stdout=log, stderr=subprocess.STDOUT)
(folder / f"{target}.code").write_text(f"{result.returncode}\n")
sys.exit(result.returncode)
