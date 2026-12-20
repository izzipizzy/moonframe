"""Retain study logs while removing local build paths and thread ids."""
import gzip
from pathlib import Path
import re
import sys

from stage import ROOT


def save(work, directory, names):
    for name in names:
        source = work / f"release-{name}.log"
        text = source.read_text()
        for path, replacement in [(work.resolve(), "<scratch>"), (work, "<scratch>"),
                                  (ROOT, "<repo>"), (Path.home(), "<home>")]:
            text = text.replace(str(path), replacement)
        text = re.sub(r"(?:/private)?/var/folders/[^\s:]+", "<temporary>", text)
        text = re.sub(r"(thread '[^']+') \(\d+\)", r"\1", text)
        assert "/Users/" not in text and "/tmp/mf-" not in text
        path = directory / f"{name}.log"
        if len(text) < 8000:
            with path.open("x") as out:
                out.write(text)
        else:
            with Path(str(path) + ".gz").open("xb") as out:
                out.write(gzip.compress(text.encode(), mtime=0))


if __name__ == "__main__":
    save(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3:])
