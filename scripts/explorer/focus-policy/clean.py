"""Apply the saved upstream diff to a fresh stock GPUI package."""
from pathlib import Path
import hashlib
import shutil
import subprocess
import sys

here = Path(__file__).resolve().parent
prior, out = [Path(p).resolve() for p in sys.argv[1:]]
gp, = (Path.home() / ".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")
src = out / "revised"
shutil.copytree(gp, src)
for name in ("args.json", "artifacts.jsonl"):
    shutil.copyfile(prior / name, out / name)
(src / "src/elements/div").mkdir(exist_ok=True)
with (here / "gpui.patch").open() as diff:
    subprocess.run(["patch", "-F0", "-p1"], cwd=src, stdin=diff, check=True)
for rel in ("src/elements/div.rs", "src/elements/div/lifecycle.rs"):
    print(rel, hashlib.sha256((src / rel).read_bytes()).hexdigest())
assert (src / "src/elements/div/lifecycle.rs").read_bytes() == (here / "lifecycle.rs").read_bytes()
