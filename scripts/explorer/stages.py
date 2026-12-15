"""Join one isolated screen probe run to its app trace. All offsets in µs."""

import argparse
import csv
from pathlib import Path
import re
from statistics import median
import sys

PROBE = re.compile(r"^(\d+) ([\d.]+) ms \(([\d.]+)% ink\) posted_us=(\d+)$")
MARK = re.compile(r"(?:^|interaction )(\d+) ([a-z]+) ([a-z]+)$")
STAGES = [
    ("send", "explorer"),
    ("updated", "explorer"),
    ("settled", "explorer"),
    ("enqueue", "files"),
    ("receive", "files"),
    ("index", "files"),
    ("indexed", "files"),
    ("publish", "files"),
    ("apply", "files"),
    ("applied", "files"),
]


def samples(probe, trace, renderer, submitted=False):
    steps = STAGES + [("build", renderer), ("built", renderer)]
    if submitted:
        steps.append(("submitted", renderer))
    marks = [
        (int(match[1]), match[2], match[3])
        for line in trace.splitlines()
        if (match := MARK.search(line))
    ]
    marks.sort(key=lambda mark: mark[0])
    count = 0
    for line in probe.splitlines():
        if not (match := PROBE.fullmatch(line)):
            continue
        number, ms, ink, posted = match.groups()
        total = round(float(ms) * 1000)
        start = int(posted)
        # Click and collapse must never overlap. Reject missing stages and
        # concurrent work instead of pairing an unrelated publish with a click.
        if int(number) != count + 1 or not 0 < total < 750_000 or float(ink) < 3:
            raise ValueError(f"invalid probe sequence at {number}")
        offsets = {}
        for at, stage, owner in marks:
            if not start <= at <= start + total or (stage, owner) not in steps:
                continue
            if stage in {"build", "built"}:
                if "applied" not in offsets or "built" in offsets:
                    continue
            if stage == "submitted" and ("built" not in offsets or stage in offsets):
                continue
            if stage in offsets:
                raise ValueError(f"overlapping {stage} at {number}")
            offsets[stage] = at - start
        if list(offsets) != [stage for stage, _ in steps]:
            raise ValueError(f"incomplete or reordered sample {number}: {offsets}")
        yield [count, start, total, ink, *offsets.values()]
        count += 1
    if count < 2:
        raise ValueError("expected warmup and samples")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("renderer", choices=["rune", "gpui"])
    parser.add_argument("probe", type=Path)
    parser.add_argument("trace", type=Path)
    parser.add_argument("--submitted", action="store_true", help="require the first frame report after build")
    args = parser.parse_args()
    rows = list(samples(args.probe.read_text(), args.trace.read_text(), args.renderer, args.submitted))
    writer = csv.writer(sys.stdout, lineterminator="\n")
    labels = ["sample", "posted_us", "visible_us", "ink_pct"]
    labels += [name for name, _ in STAGES] + ["build", "built"]
    if args.submitted:
        labels.append("submitted")
    writer.writerow(labels)
    writer.writerows(rows)
    for left, right in zip(["posted_us", *labels[4:]], [*labels[4:], "visible_us"]):
        durations = [
            row[labels.index(right)] - (0 if left == "posted_us" else row[labels.index(left)])
            for row in rows[1:]
        ]
        print(f"{left} to {right} {median(durations):.1f}", file=sys.stderr)
    print(f"warm total {median(row[2] for row in rows[1:]):.1f}", file=sys.stderr)


if __name__ == "__main__":
    main()
