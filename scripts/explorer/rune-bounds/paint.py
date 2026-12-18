"""Find which CPU instance attributes differ, preserving draw order."""
import csv
from pathlib import Path
import re
import sys

FIELDS = ["rect", "radii", "fill", "border", "params", "clip", "fade"]


def draws(path):
    with path.open() as lines:
        for line in lines:
            if line.startswith("draw "):
                _, seq, index, data = line.split(" ", 3)
                yield int(seq), int(index), re.findall(r"\[([^]]+)\]", data)


def compare(folder, baseline):
    a, b = (draws(folder / f"{v}.txt") for v in (baseline, "indexed"))
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["frame", "index", "rect", "radii", "field", baseline, "indexed"])
    observed = False
    for (seq, i, x), (other, j, y) in zip(a, b, strict=True):
        observed = True
        if (seq, i) != (other, j):
            raise ValueError((seq, i, other, j))
        for name, left, right in zip(FIELDS, x, y, strict=True):
            if left != right:
                writer.writerow([seq, i, x[0], x[1], name, left, right])
    if not observed:
        raise ValueError("no draws")


if __name__ == "__main__":
    compare(Path(sys.argv[1]), "stock" if "--stock" in sys.argv else "eager")
