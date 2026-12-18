"""Seal selected build, failure, timing and validation logs with sanitized paths."""
import gzip
import hashlib
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from collect import DIR, ROOT

scratch = Path(sys.argv[1])
dest = Path(sys.argv[2]) if len(sys.argv) > 2 else DIR
sensitive = re.compile(rb"/Users/|/var/folders/|/tmp/mf-")
for path in sorted(scratch.glob("stages-*.log")):
    text = path.read_text().replace(str(ROOT), "<repo>")
    for root in (scratch.resolve(), scratch):
        text = text.replace(str(root), "<scratch>")
    text = re.sub(r"(?:/private)?/var/folders/[^\s:]+", "<temporary>", text)
    if text:
        with (dest / path.name).open("x") as file:
            file.write(text)
lines = []
for path in sorted(dest.iterdir()):
    data = path.read_bytes()
    if sensitive.search(gzip.decompress(data) if path.suffix == ".gz" else data):
        raise SystemExit(f"check paths in {path.name}")
    lines.append(f"{hashlib.sha256(data).hexdigest()}  {path.name}\n")
with (dest / "SHA256SUMS").open("x") as file:
    file.writelines(lines)
print("sealed", len(lines), "files")
