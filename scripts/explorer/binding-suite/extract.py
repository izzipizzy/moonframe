"""Exercise offline replay and two destructive controls in a disposable copy."""
from pathlib import Path
import subprocess
import sys
import tempfile
from zipfile import ZipFile, ZIP_DEFLATED

here = Path(__file__).resolve().parent
raw = here.parent / "raw" / here.name


def run(directory, failure=None):
    result = subprocess.run([sys.executable, "-IB", "binding-suite/replay.py"], cwd=directory,
                            text=True, capture_output=True)
    if failure:
        if not result.returncode or failure not in result.stderr:
            raise RuntimeError(result)
        print("Rejected", failure)
    else:
        result.check_returncode()
        print(result.stdout.strip())


with tempfile.TemporaryDirectory() as tmp:
    base = Path(tmp)
    copy = base / "unpacked"
    with ZipFile(base / "study.zip", "w", ZIP_DEFLATED) as archive:
        for file in [*here.glob("*.py"), *raw.rglob("*")]:
            if file.is_file():
                archive.write(file, file.relative_to(here.parent))
    with ZipFile(base / "study.zip") as archive:
        archive.extractall(copy)
    run(copy)
    data = copy / "raw" / here.name
    table = data / "summary.csv"
    original = table.read_bytes()
    table.write_bytes(original[:-1])
    run(copy, "summary.csv reconstruction")
    table.write_bytes(original)
    log = data / "both/lib.log"
    log.write_text(log.read_text().replace(" ... ok", " ... missing", 1))
    run(copy, "both/lib coverage")
