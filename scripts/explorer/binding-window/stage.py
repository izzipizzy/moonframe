"""Use the button-interrupt scratch app, including its restricted input worker."""
from pathlib import Path
import shutil
import subprocess
import sys

here = Path(__file__).resolve().parent
base = Path(sys.argv[1]).resolve()
subprocess.run([sys.executable, "-IB", here.parent / "button-interrupt/stage.py",
                base, "guest"], check=True)
src = base / "project/crates/moonframe/src/render/elements.rs"
assert src.resolve().is_relative_to(base)
text = (here.parents[2] / "crates/moonframe/src/render/elements.rs").read_text()
line = "        let mut element = GpuiButton::new(place.id());"
assert text.count(line) == 1
src.write_text(text.replace(line, line + """
        // Scratch study only. Keep a drag binding on the same GPUI element.
        if self.label == "Target" {
            element.interactivity().on_drag((), |_, _, _, cx| cx.new(|_| Empty));
        }"""))
gpui, = (Path.home() / ".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")
revised = base / "revised-gpui"
shutil.copytree(gpui, revised)
(revised / "src/elements/div").mkdir(exist_ok=True)
with (here.parent / "gesture-bindings/gpui.patch").open() as patch:
    subprocess.run(["patch", "-F0", "-p1"], cwd=revised, stdin=patch, check=True)
