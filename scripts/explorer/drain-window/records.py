"""Preserve build logs, including timeout and setup failures, without host paths."""
from pathlib import Path
import sys

work = Path(sys.argv[1]).resolve()
out = Path(sys.argv[2])
for name in ("stage", "base", "base-focused", "candidate-focused"):
    source = (work / (name + ".log")).read_text()
    source = source.replace(str(work), "<work>").replace(str(work.parent.parent), "<repo>")
    if "/Users/" in source or "/var/folders/" in source:
        raise ValueError(name)
    with (out / (name + ".log")).open("x") as dest:
        dest.write(source)
