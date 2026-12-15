"""Validate Core Video targets and optionally bracket same-run visible.swift pair rows."""

import argparse
from bisect import bisect_right
from collections import Counter, defaultdict
import csv
import gzip
from math import ceil, isfinite
from pathlib import Path
from statistics import median
import sys

FIELDS = ("display builtin index count displays numer denom epoch_us origin end "
          "entry now now_flags target target_flags video scale period rate").split()
HOST_VALID = 1 << 1
VIDEO_VALID = 1 << 0
PERIOD_VALID = 1 << 3
RATE_VALID = 1 << 4
REQUIRED = HOST_VALID | VIDEO_VALID | PERIOD_VALID


def load(path):
    opener = gzip.open if path.suffix == ".gz" else open
    with opener(path, "rt", newline="") as stream:
        return read(stream)


def read(stream):
    reader = csv.DictReader(stream)
    if reader.fieldnames != FIELDS:
        raise ValueError("unexpected display CSV header")
    groups = defaultdict(list)
    run = None
    for raw in reader:
        if None in raw or None in raw.values():
            raise ValueError(f"partial or extra fields at line {reader.line_num}")
        row = {k: float(v) if k == "rate" else int(v) for k, v in raw.items()}
        metadata = tuple(row[k] for k in ("displays", "numer", "denom", "epoch_us", "origin", "end"))
        if min(metadata) <= 0 or (run is not None and metadata != run):
            raise ValueError("inconsistent run or invalid clock")
        run = metadata
        rows = groups[row["display"]]
        if row["index"] != len(rows):
            raise ValueError(f"missing or reordered sample at line {reader.line_num}")
        if (not row["now_flags"] & HOST_VALID or row["target_flags"] & REQUIRED != REQUIRED
                or not row["origin"] <= row["now"] <= row["entry"] <= row["end"]
                or row["target"] <= 0 or row["scale"] <= 0 or row["period"] <= 0
                or row["builtin"] not in (0, 1)
                or (row["target_flags"] & RATE_VALID and
                    (not isfinite(row["rate"]) or row["rate"] <= 0))):
            raise ValueError(f"invalid timestamp at line {reader.line_num}")
        if rows:
            prev = rows[-1]
            if any(row[k] != prev[k] for k in ("count", "builtin", "scale", "period")):
                raise ValueError("display metadata changed")
            if any(row[k] <= prev[k] for k in ("entry", "now", "target", "video")):
                raise ValueError("clock did not advance")
            if (row["video"] - prev["video"]) % row["period"]:
                raise ValueError("non-integral video step")
        rows.append(row)
    if not run or len(groups) != run[0] or any(
            len(rows) < 2 or len(rows) != rows[0]["count"] for rows in groups.values()):
        raise ValueError("incomplete run")
    return groups


def us(row, ticks):
    return ticks * row["numer"] / (row["denom"] * 1000)


def distribution(values):
    ordered = sorted(values)
    return dict(min=ordered[0], median=median(ordered),
                p95=ordered[ceil(len(ordered) * .95) - 1], max=ordered[-1])


def summary(rows):
    first = rows[0]
    gaps = Counter((b["video"] - a["video"]) // first["period"]
                   for a, b in zip(rows, rows[1:]))
    intervals = {field: [us(first, b[field] - a[field]) for a, b in zip(rows, rows[1:])]
                 for field in ("target", "entry")}
    lead = [us(r, r["target"] - r["entry"]) for r in rows]
    return dict(display=first["display"], builtin=first["builtin"], callbacks=len(rows),
                nominal_hz=first["scale"] / first["period"], video_steps=dict(gaps),
                missing_slots=sum((step - 1) * n for step, n in gaps.items()),
                late_entries=sum(t <= 0 for t in lead),
                target_us=distribution(intervals["target"]),
                entry_us=distribution(intervals["entry"]),
                lead_us=distribution(lead),
                target_hz=distribution([1e6 / t for t in intervals["target"]]))


def bracket(targets, start, end):
    """Use the half-open convention (post, display], with microsecond timestamps."""
    if not targets[0] <= start < end < targets[-1]:
        raise ValueError("click outside target coverage")
    left = bisect_right(targets, start)
    right = bisect_right(targets, end)
    return dict(observed_targets=right - left, next_after_post_us=targets[left] - start,
                since_target_us=end - targets[right - 1], until_target_us=targets[right] - end)


def joined(groups, path):
    # visible.swift chooses the first SCDisplay and does not log its ID.
    if len(groups) != 1:
        raise ValueError("paired clicks require a single active display")
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
    try:
        from windows import clicks
    finally:
        sys.path.pop(0)

    rows = next(iter(groups.values()))
    first = rows[0]
    if summary(rows)["missing_slots"]:
        raise ValueError("target coverage has missing slots")
    targets = [round(us(r, r["target"])) for r in rows]
    epoch_offset = first["epoch_us"] - us(first, first["origin"])
    for click in clicks(path):
        start = click["uptime_us"]
        if abs(click["posted_us"] - start - epoch_offset) > 2000:
            raise ValueError("click and display clocks disagree")
        yield dict(**click, display=first["display"],
                   **bracket(targets, start, click["display_us"]))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv", type=Path)
    parser.add_argument("--pairs", type=Path)
    args = parser.parse_args()
    try:
        groups = load(args.csv)
        if args.pairs:
            data = list(joined(groups, args.pairs))
            writer = csv.DictWriter(sys.stdout, fieldnames=data[0].keys(), lineterminator="\n")
            writer.writeheader()
            writer.writerows(data)
        else:
            for rows in groups.values():
                for key, value in summary(rows).items():
                    print(key, value)
    except (ValueError, OSError) as error:
        parser.error(str(error))
