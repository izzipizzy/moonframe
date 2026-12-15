"""Classify differences from semantic eager at the same refill policy."""

from collections import Counter
import csv
from itertools import groupby
from pathlib import Path
import sys

from run import VARIANTS

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "rune-bounds"))
from paint import FIELDS, draws


def moving(folder, mode):
    for frame, group in groupby(draws(folder / f"{mode}.motion"), key=lambda r: r[0]):
        if frame > 208:
            return
        yield frame, [attrs for _, _, attrs in group]


def compare(folder):
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(("variant", "frame", "field", "width", "height", "changes", "first_keyed", "first_variant"))
    for mode in VARIANTS:
        if mode.endswith("keyed"):
            continue
        reference = "early-keyed" if mode.startswith("early-") else "keyed"
        for expected, actual in zip(moving(folder, reference), moving(folder, mode), strict=True):
            frame, a = expected
            assert frame == actual[0]
            counts = Counter()
            examples = {}
            for x, y in zip(a, actual[1], strict=True):
                for name, old, new in zip(FIELDS, x, y, strict=True):
                    if old != new:
                        key = (name, *x[0].split(", ")[2:])
                        counts[key] += 1
                        examples.setdefault(key, (old, new))
            for key, count in counts.items():
                out.writerow((mode, frame, *key, count, *examples[key]))


if __name__ == "__main__":
    compare(Path(sys.argv[1]))
