"""Redact scratch paths and checksum the newly generated evidence once."""
import gzip
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from record import RAW, ROOT, sha

work = Path(sys.argv[1])
dest = Path(sys.argv[2]) if len(sys.argv) > 2 else RAW
if (dest / "SHA256SUMS").exists():
    raise SystemExit("already sealed")
for log in sorted(work.glob("paired-*.log")):
    text = log.read_text().replace(str(ROOT), "<repo>")
    for path in [work.resolve(), work]:
        text = text.replace(str(path), "<work>")
    text = re.sub(r"(?:/private)?/var/folders/[^\s:]+", "<temporary>", text)
    if text and not ((dest / log.name).exists() and (dest / log.name).read_text() == text):
        with (dest / log.name).open("x") as out:
            out.write(text)
lines = []
for path in sorted(dest.iterdir()):
    data = path.read_bytes()
    plain = gzip.decompress(data) if path.suffix == ".gz" else data
    if re.search(rb"/Users/|/var/folders/|/tmp/mf-", plain):
        raise ValueError(path.name)
    lines.append(f"{sha(data)}  {path.name}\n")
with (dest / "SHA256SUMS").open("x") as file:
    file.writelines(lines)
print("sealed", len(lines), "files")
