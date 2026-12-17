"""Apply only this candidate to an untouched GPUI 0.3.0 source copy."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys

here = Path(__file__).resolve().parent
base = Path(sys.argv[1]).resolve()
stock, = (Path.home() / ".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")
initial = sys.argv[2:] == ["--initial"]
assert initial or len(sys.argv) == 2
out = base / ("initial" if initial else "revised")
source = out / "revised"
div = "src/elements/div.rs"
tests = "src/elements/div/bindings.rs"
raw = here.parent / "raw" / here.name
patch = raw / "first-gpui.patch" if initial else here / "gpui.patch"
suite = raw / "first-bindings.rs" if initial else here / "bindings.rs"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


assert digest(stock / div) == "1774c5aef529b8bd64c129c6918c7e215779c90d4b1988c5e646bce055e49b86"
shutil.copytree(stock, source)
for filename in ("args.json", "artifacts.jsonl"):
    shutil.copyfile(base / "prior" / filename, out / filename)
(source / tests).parent.mkdir(exist_ok=True)
with patch.open() as stream:
    subprocess.run(["patch", "-F0", "-p1"], stdin=stream, cwd=source, check=True)
assert (source / tests).read_bytes() == suite.read_bytes()


def sources(root):
    return {p.relative_to(root).as_posix(): digest(p) for p in root.rglob("*.rs")}


before, after = sources(stock), sources(source)
changed = {k for k in before.keys() | after.keys() if before.get(k) != after.get(k)}
assert changed == {div, tests}, changed
for name, path in (
    ("stock", stock / div),
    ("prior", base / "prior" / "revised" / div),
    (out.name, source / div),
    ("bindings.rs", source / tests),
    ("gpui.patch", patch),
    ("prior.patch", here.parent / "focus-policy/gpui.patch"),
    ("args.json", out / "args.json"),
    ("artifacts.jsonl", out / "artifacts.jsonl"),
    ("compile.py", here.parent / "custom-press/compile.py"),
    ("clang", here.parent / "presentation/clang"),
):
    print(name, digest(path))
