"""Save normalized local transcripts in a new directory."""
import gzip
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

HERE = Path(__file__).resolve().parent


def save(work, raw):
    meta = json.loads((work / "runs.json").read_text())
    meta["sources"] = {name: sha256((HERE / name).read_bytes()).hexdigest()
                       for name in ("rune.patch", "focus.py", "stage.py")}
    meta["lock_sha256"] = sha256((work / "Cargo.lock").read_bytes()).hexdigest()
    raw.mkdir(parents=True, exist_ok=True)
    if any(raw.iterdir()):
        raise ValueError("expected empty output")
    for row in meta["attempts"]:
        title = row["name"] + ".log"
        text = (work / title).read_text()
        text = text.replace(str(work), "<scratch>").replace(str(Path.home()), "<home>")
        text = re.sub(r"(thread '[^']+') \(\d+\)", r"\1", text)
        text = re.sub(r"/(?:private/)?var/folders/[^\s:]+", "<temporary>", text)
        if "/Users/" in text or "/tmp/mf-" in text or row["marker"] not in text:
            raise ValueError(title)
        (raw / (title + ".gz")).write_bytes(gzip.compress(text.encode(), mtime=0))
    (raw / "runs.json").write_text(json.dumps(meta, indent=2) + "\n")
    sums = [f"{sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in sorted(raw.iterdir())]
    (raw / "SHA256SUMS").write_text("".join(sums))


if __name__ == "__main__":
    save(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve())
