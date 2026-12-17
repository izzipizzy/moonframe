"""Apply the complete diff without fuzz to an untouched GPUI package."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

here = Path(__file__).resolve().parent
base = Path(sys.argv[1]).resolve()
gp, = (Path.home()/".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")
patch = here/"gpui.patch"
assert patch.read_bytes() == (base/"gpui.patch").read_bytes()
print("gpui.patch",hashlib.sha256(patch.read_bytes()).hexdigest())
with tempfile.TemporaryDirectory(dir=base) as folder:
    scratch = Path(folder)/"gpui"
    shutil.copytree(gp,scratch)
    with patch.open() as source:
        subprocess.run(["patch","-p1","-F0"],cwd=scratch,stdin=source,check=True)
    for line in patch.read_text().splitlines():
        if not line.startswith("+++ b/"):
            continue
        path=line[6:]
        data=(scratch/path).read_bytes()
        assert b"probe_tree(" not in data and b"probe_action(" not in data and b"LISTENER_ARM" not in data
        if path.endswith("/debug.rs"):
            assert b"mod pointer;" in data and b"mod overlap;" in data
        elif path.endswith(("/overlap.rs","/pointer.rs")):
            assert data==(here/Path(path).name).read_bytes()
        else:
            assert data==(base/"revised"/path).read_bytes()
        print(path,hashlib.sha256(data).hexdigest())

