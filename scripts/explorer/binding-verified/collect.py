"""Collect sanitized inputs once. Never replace a prior measurement."""
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from replay import CHECKS, RAW, manifest, tables

work = Path(sys.argv[1]).resolve()
RAW.mkdir(exist_ok=True)
if any(RAW.iterdir()):
    sys.exit("use an empty evidence folder")
sources = [work / name for name in (
    "proof.json", "stage.log", "guest.log", "session.log", "compile.log", "cleanup.log",
    "timing.log", "check.jsonl", "pilot.jsonl", "main.jsonl", "guest.jsonl",
    "live/build-stock.log", "live/build-revised.log",
    "dense/stock-library.log", "dense/revised-library.log",
    "dense/stock-tests.log", "dense/revised-tests.log",
)]
sources.extend(sorted(work.glob("failure-*")))
for source in sources:
    data = source.read_text().replace(str(work), "<work>").replace(
        str(work).removeprefix("/private"), "<work>")
    if re.search(r"/Users/|/private/|/tmp/|/var/folders/|mf-validation|worktree-green", data):
        sys.exit(f"check paths in {source.name}")
    (RAW / source.name).write_text(data)
for name, data in tables().items():
    (RAW / name).write_bytes(data)
CHECKS.write_text(manifest())
