"""Make disposable source trees from the complete published package."""
from pathlib import Path
import shutil
import subprocess
import sys

root = Path(sys.argv[1]).resolve()
kit = Path(__file__).resolve().parents[1]
package, = Path.home().glob(".cargo/registry/src/index.crates.io-*/gpui-0.3.0")
patches = {"gesture": "gesture-bindings", "overlap": "overlap-press", "fixed": "binding-suite"}
for arm in sys.argv[2:]:
    folder = root / arm
    src = folder / "crates/gpui"
    shutil.copytree(package, src)
    shutil.copytree(root / "assets", folder / "assets")
    order = {"stock": [], "both": ["gesture", "overlap"], "reverse": ["overlap", "gesture"],
             "fixed_both": ["fixed", "overlap"], "fixed_reverse": ["overlap", "fixed"]}
    with (folder / "patch.log").open("x") as log:
        for name in order.get(arm, [arm]):
            patch = kit / patches[name] / "gpui.patch"
            for line in patch.read_text().splitlines():
                if line.startswith("+++ b/"):
                    (src / line[6:]).parent.mkdir(exist_ok=True, parents=True)
            print(name, file=log, flush=True)
            subprocess.run(["patch", "-p1", "-F0", "-f", "-i", str(patch)], cwd=src,
                           stdout=log, stderr=subprocess.STDOUT, check=True)
