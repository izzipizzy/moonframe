"""Apply the independent GPUI diff, then compare sources to the measured build."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from cases import tests

here = Path(__file__).resolve().parent
base = Path(sys.argv[1]).resolve()
gp, = (Path.home() / ".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")
artifact = here / "gpui.patch"
assert artifact.read_bytes() == (base / "gpui.patch").read_bytes()
print("gpui.patch", hashlib.sha256(artifact.read_bytes()).hexdigest())
with tempfile.TemporaryDirectory(dir=base) as tmp:
    root = Path(tmp) / "gpui"
    shutil.copytree(gp, root)
    with artifact.open() as source:
        subprocess.run(["patch", "-p1", "-F0"], cwd=root, stdin=source, check=True)
    for name in ("src/element.rs", "src/window/a11y.rs", "src/window/a11y/press.rs",
                 "src/window.rs", "src/window/a11y/debug.rs", "src/window/a11y/debug/listener_press.rs"):
        data = (root / name).read_bytes()
        print(name, hashlib.sha256(data).hexdigest())
        assert b"probe_action(" not in data and b"probe_tree(" not in data and b"LISTENER_ARM" not in data
        if name.endswith("/listener_press.rs"):
            assert data.decode() == tests()
            (base / "upstream_tests.rs").write_bytes(data)
        elif name.endswith("/debug.rs"):
            assert data.endswith(b"mod listener_press;\n")
        else:
            assert data == (base / "revised" / name).read_bytes()

