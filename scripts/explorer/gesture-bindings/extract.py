"""Replay a minimal ZIP, then confirm a damaged CSV fails both independent checks."""
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

here = Path(__file__).resolve().parent
raw = here.parent / "raw" / here.name
root = here.parents[2]
with tempfile.TemporaryDirectory(dir=sys.argv[1] if len(sys.argv) > 1 else None) as folder:
    work = Path(folder).resolve()
    with zipfile.ZipFile(work / "kit.zip", "w") as kit:
        for directory in (here, raw):
            for path in directory.iterdir():
                if path.is_file():
                    kit.write(path, path.relative_to(root))
    with zipfile.ZipFile(work / "kit.zip") as kit:
        kit.extractall(work)
    command = [sys.executable, "-B", str(here.relative_to(root) / "replay.py"), "-v"]
    subprocess.run(command, cwd=work, check=True)
    with (work / raw.relative_to(root) / "samples.csv").open("ab") as stream:
        stream.write(b"damaged\n")
    negative = subprocess.run(command, cwd=work, capture_output=True, text=True)
    assert negative.returncode == 1, negative.returncode
    for name in ("test_rebuilt_csv", "test_manifest"):
        assert "FAIL: " + name in negative.stderr, negative.stderr
    print("Extracted CSV tampering rejected by reconstruction and manifest.")
