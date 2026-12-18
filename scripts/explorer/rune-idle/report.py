"""Summarize construction and check the transition to host idle per process."""

import csv
from itertools import groupby
from math import ceil
from pathlib import Path
from statistics import median
import sys

from measure import CASES


def groups(path):
    with path.open() as source:
        for pair, rows in groupby(csv.DictReader(source), lambda r: (r["batch"], r["sample"])):
            yield pair, list(rows)


def report(folder):
    warm = {case: [] for case in CASES}
    counts = set()
    expected = ((str(b), str(s)) for b in (1, 2) for s in range(16))
    samples = groups(folder / "raw.csv")
    motion = groups(folder / "motion.csv")
    for pair, (sample, rows), (trace, steps) in zip(expected, samples, motion, strict=True):
        if pair != sample or pair != trace or [r["case"] for r in rows] != CASES:
            raise ValueError(f"incomplete or misordered replay {pair}")
        settled = rows[-2]
        if any(steps[-1][k] != settled[k] for k in steps[-1] if k != "step"):
            raise ValueError(f"settle records differ {pair}")
        for i, step in enumerate(steps, 1):
            if int(step["step"]) != i or int(step["idle"]) != (i == len(steps)):
                raise ValueError(f"unexpected continuation {pair} step {i}")
        for r in rows + steps:
            if any(int(r[k]) for k in ("timer", "live", "wakes")):
                raise ValueError(f"wake observed {pair}")
            if (r["animating"], r["idle"]) != (("1", "0") if r["sources"] else ("0", "1")):
                raise ValueError(f"motion and idle disagree {pair}")
        counts.add(len(steps))
        if sample[1] != "0":
            for row in rows:
                warm[row["case"]].append(row)

    print("steps after clean until idle", sorted(counts))
    print("case total view left right paint left_rows right_rows (median/p95 ms) row_share")
    for case, rows in warm.items():
        values = []
        for field in ("total", "view", "left", "right", "paint", "left_rows", "right_rows"):
            times = sorted(float(row[field + "_ms"]) for row in rows)
            values.append(f"{median(times):.4f}/{times[ceil(0.95 * len(times)) - 1]:.4f}")
        shares = [
            (float(r["left_rows_ms"]) + float(r["right_rows_ms"])) / float(r["view_ms"])
            for r in rows if float(r["view_ms"]) > 0
        ]
        print(case, *values, f"{median(shares):.1%}" if shares else "-")


if __name__ == "__main__":
    report(Path(sys.argv[1]))
