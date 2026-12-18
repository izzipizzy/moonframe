"""Prove isolated reconstruction and test damage only on extracted copies."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from zipfile import ZipFile, ZIP_DEFLATED

here = Path(__file__).resolve().parent
kit = here.parent
raw = kit / "raw" / here.name
with tempfile.TemporaryDirectory(dir=sys.argv[1] if len(sys.argv) > 1 else None) as scratch:
    root = Path(scratch)
    with ZipFile(root / "study.zip", "w", ZIP_DEFLATED) as archive:
        for p in [*here.glob("*.py"), *raw.iterdir(), kit / "binding-cost/report.py"]:
            if p.is_file():
                archive.write(p, p.relative_to(kit))
    with ZipFile(root / "study.zip") as archive:
        archive.extractall(root)
    command = [sys.executable, "-IB", "binding-verified/replay.py", "-v"]
    subprocess.run(command, cwd=root, check=True)

    def reject(filename, transform, test):
        path = root / raw.relative_to(kit) / filename
        original = path.read_text()
        path.write_text(transform(original))
        result = subprocess.run(command, cwd=root, text=True, capture_output=True)
        assert result.returncode == 1, result.stderr
        for name in (test, "test_manifest"):
            assert "FAIL: " + name in result.stderr, result.stderr
        path.write_text(original)
        print("rejected", filename, test)

    def drop_receipt(data):
        lines = data.splitlines()
        run = json.loads(lines[1])
        next(e for e in run["events"] if e["step"] == "fresh")["count"] -= 1
        lines[1] = json.dumps(run)
        return "\n".join(lines) + "\n"

    reject("guest.csv", lambda data: data[:-1], "test_rebuilt_csv")
    reject("summary.csv", lambda data: data[:-1], "test_rebuilt_csv")
    reject("guest.jsonl", drop_receipt, "test_live")
    reject("main.jsonl", lambda data: data.replace(",1024,1024,", ",1024,1023,", 1), "test_dense")
