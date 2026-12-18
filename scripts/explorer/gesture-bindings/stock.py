"""Isolate a clean stock control and audit the original instrumented cache."""
from pathlib import Path
import hashlib
import json
import shutil
import sys

root = Path(sys.argv[1]).resolve()
out = root / "clean"
stock, = (Path.home() / ".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")
source = out / "revised"
shutil.copytree(stock, source)
for name in ("args.json", "artifacts.jsonl"):
    shutil.copyfile(root / "prior" / name, out / name)
args, _ = json.loads((out / "args.json").read_text())
cache = Path(args[args.index("--edition=2024") + 1]).parent


def files(directory):
    return {f.relative_to(directory).as_posix(): hashlib.sha256(f.read_bytes()).hexdigest()
            for f in directory.rglob("*.rs")}


before, cached = files(stock / "src"), files(cache)
assert files(source / "src") == before
print("stock", before["elements/div.rs"])
print("cached", cached["elements/div.rs"])
assert cached["elements/div.rs"] == before["elements/div.rs"]
for key in sorted(before.keys() | cached.keys()):
    if before.get(key) != cached.get(key):
        print("cache differs", key, before.get(key), cached.get(key))
