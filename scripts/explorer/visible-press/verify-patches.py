"""Apply the clean deltas in fresh temporary copies of only the touched files."""
from pathlib import Path
import difflib
import hashlib
import shutil
import subprocess
import tempfile
import sys

here = Path(__file__).resolve().parent
cargo = Path.home() / ".cargo"
gpui, = cargo.glob("registry/src/index.crates.io-*/gpui-0.3.0")
rune, = cargo.glob("git/checkouts/rune-*/a8ca769")
for engine, root, paths in [
    ("gpui", gpui, ["src/element.rs","src/window.rs"]),
    ("rune", rune, ["crates/rune/src/a11y/actions.rs","crates/rune/src/runtime/input/action.rs"]),
]:
    with tempfile.TemporaryDirectory() as tmp:
        target = Path(tmp)
        for rel in paths:
            (target/rel).parent.mkdir(parents=True,exist_ok=True)
            shutil.copyfile(root/rel,target/rel)
        patches = [here / (engine+".patch")]
        if engine == "gpui":
            patches.insert(0,here.parent/"native-geometry/gpui.patch")
        for patch in patches:
            subprocess.run(["patch","-p1","-i",str(patch)],cwd=target,check=True)
        diff = []
        for rel in paths:
            before = (root/rel).read_text()
            after = (target/rel).read_text()
            assert "VISIBLE_PRESS_CONTROL" not in after
            diff.extend(difflib.unified_diff(before.splitlines(True),after.splitlines(True),"a/"+rel,"b/"+rel))
            print(engine,rel,hashlib.sha256(before.encode()).hexdigest(),hashlib.sha256(after.encode()).hexdigest())
        output = here / ("gpui-full.patch" if engine == "gpui" else "rune.patch")
        if "--emit" in sys.argv and engine == "gpui":
            output.write_text("".join(diff))
        assert "".join(diff) == output.read_text()
