"""Check the distributable patch against an unmodified, local GPUI 0.3.0 package."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

gp, = (Path.home() / ".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")
here = Path(__file__).resolve().parent
base = Path(sys.argv[1]).resolve()
artifact = here / "gpui.patch"
assert artifact.read_bytes() == (base / "gpui.patch").read_bytes()
with tempfile.TemporaryDirectory(dir=base) as folder:
    root = Path(folder) / "gpui"
    shutil.copytree(gp, root)
    with artifact.open() as patch:
        subprocess.run(["patch", "-p1", "-F0"], cwd=root, stdin=patch, check=True)
    for name in ("src/element.rs", "src/window.rs", "src/window/a11y/debug.rs",
                 "src/window/a11y/debug/listener_press.rs"):
        body = (root / name).read_bytes()
        print(name, hashlib.sha256(body).hexdigest())
        if name.endswith("listener_press.rs"):
            assert body == (here / "listener_press.rs").read_bytes()
        assert b"LISTENER_ARM" not in body and b"probe_action(" not in body

