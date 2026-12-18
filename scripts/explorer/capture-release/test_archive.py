"""Replay only the scripts and recordings that accompany the exported study."""
from pathlib import Path
import subprocess
import sys
import tempfile
from zipfile import ZipFile

base = Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as tmp:
    tmp = Path(tmp)
    packed = tmp / "study.zip"
    with ZipFile(packed, "x") as archive:
        for pattern in ("capture-release/*.py", "review-scale/*.py", "raw/capture-release/*"):
            for path in base.glob(pattern):
                if path.is_file():
                    archive.write(path, Path("scripts/explorer") / path.relative_to(base))
    unpacked = tmp / "unpacked"
    with ZipFile(packed) as archive:
        archive.extractall(unpacked)
    for script in ("measure.py", "test_measure.py"):
        subprocess.run([sys.executable, "-I", "-B", "-c",
                        "import runpy,sys;sys.path.insert(0, 'scripts/explorer/capture-release');"
                        "runpy.run_path(sys.argv.pop(), run_name='__main__')",
                        "scripts/explorer/capture-release/" + script], cwd=unpacked, check=True)
