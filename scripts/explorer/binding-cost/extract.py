"""Replay a minimal ZIP, then confirm a damaged CSV fails both independent checks."""
from pathlib import Path
import json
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
    command = [sys.executable, "-IB", str(here.relative_to(root) / "replay.py"), "-v"]
    subprocess.run(command, cwd=work, check=True)
    extracted = work / raw.relative_to(root)

    def reject(*tests):
        negative = subprocess.run(command, cwd=work, capture_output=True, text=True)
        assert negative.returncode == 1, negative.returncode
        for name in tests:
            assert "FAIL: " + name in negative.stderr, negative.stderr

    table = extracted / "samples.csv"
    pristine = table.read_bytes()
    table.write_bytes(pristine + b"damaged\n")
    reject("test_rebuilt_csv", "test_manifest")
    table.write_bytes(pristine)
    print("Extracted CSV tampering rejected by reconstruction and manifest.")
    trace = extracted / "main.jsonl"
    lines = trace.read_text().splitlines()
    row = json.loads(lines[0])
    row["stdout"] = row["stdout"].replace(",1024,1024,", ",1024,1023,", 1)
    lines[0] = json.dumps(row)
    trace.write_text("\n".join(lines) + "\n")
    reject("test_timed", "test_rebuilt_csv", "test_manifest")
    print("Changing one prepaint count was also rejected by the work check.")
