"""Sanitize command logs before freezing the selected study files."""
import gzip
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from package import RAW, ROOT, sha

work = Path(sys.argv[1])
directory = Path(sys.argv[2]) if len(sys.argv) > 2 else RAW
if (directory / "SHA256SUMS").exists():
    raise SystemExit("study already sealed")
for log in sorted(work.glob("*.log")):
    if log.name.startswith("sealed"):
        continue
    text = log.read_text().replace(str(ROOT), "<repo>")
    for path in [work.resolve(), work]:
        text = text.replace(str(path), "<work>")
    text = text.replace("/var/folders/[^", "<regex>[^")
    text = re.sub(r"(?:/private)?/var/folders/[^\s:]+", "<temporary>", text)
    text = re.sub(r"/tmp/mfdrain[.][a-zA-Z0-9]+", "<guest>", text)
    text = re.sub(r"https?://[^\s'\"]+", "<transfer>", text)
    if text:
        if (directory / log.name).exists() and (directory / log.name).read_text() == text:
            continue
        with (directory / log.name).open("x") as out:
            out.write(text)
lines = []
for path in sorted(directory.iterdir()):
    data = path.read_bytes()
    plain = gzip.decompress(data) if path.suffix == ".gz" else data
    # The archived clang wrapper includes a literal mktemp template.
    plain = plain.replace(b"/tmp/mf-objects.XXXXXXXX", b"<template>")
    # Printed regex source in the unused fallback contains the literal prefix.
    plain = plain.replace(b"/var/folders/[^", b"<regex>[^")
    if re.search(rb"/Users/|/var/folders/|/tmp/mf-[a-zA-Z0-9]|/tmp/mfdrain[.]", plain):
        raise ValueError(path.name)
    lines.append(f"{sha(data)}  {path.name}\n")
with (directory / "SHA256SUMS").open("x") as file:
    file.writelines(lines)
print("sealed", len(lines), "files")
