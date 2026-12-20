"""Summarize all commits and row builds in a timed Rune frame."""
import csv
from math import ceil
from pathlib import Path
from statistics import median
import sys


def report(root):
    for variant in ("eager", "stock", "indexed"):
        if variant == "stock" and not (root / variant).exists():
            continue
        with (root / variant / "raw.csv").open() as source:
            rows = [r for r in csv.DictReader(source) if int(r["sample"])]
        for case in ("right", "left", "invalidate"):
            group = [r for r in rows if r["case"] == case]
            if len(group) != 30:
                raise ValueError((case, len(group)))
            work = {
                tuple(int(r[k]) for k in ("views", "commits", "left_rows", "right_rows"))
                for r in group
            }
            times = sorted(float(r["total_ms"]) for r in group)
            row_times = [float(r["left_rows_ms"]) + float(r["right_rows_ms"]) for r in group]
            print(variant, case, sorted(work),
                  f"frame {median(times):.4f}/{times[ceil(.95 * len(times)) - 1]:.4f}",
                  f"rows {median(row_times):.4f}")


if __name__ == "__main__":
    report(Path(sys.argv[1]))
