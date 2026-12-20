"""Offline analysis of the fresh-process study. Durations are in microseconds."""

import csv
import itertools
import json
from pathlib import Path
from statistics import median
import sys

RAW = Path(__file__).resolve().parents[1] / "raw/native-acceptance"
HOSTS = ("gpui", "rune", "rune-fixed")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def records(name):
    hashes = {file: digest for digest, file in (line.split() for line in
              (RAW / "host.sha256").read_text().splitlines())}
    for line in (RAW / name).read_text().splitlines():
        row = json.loads(line)
        require(hashes[row["host"]] == row["sha256"], "wrong build")
        yield row


def phases(row):
    anchors = [row[k] for k in ("start", "spawned", "callback", "idle", "end")]
    require(all(a <= c for a, _, c in anchors), "reversed monotonic bracket")
    for a, b in zip(anchors, anchors[1:]):
        require(a[2] < b[0] and a[1] < b[1], "anchor order")
    start, spawned, _, idle, end = anchors
    offsets = [wall - (a + b) / 2 for a, wall, b in anchors]
    display, x, _ = row["marker"]
    require(x == 640 and start[0] < display < idle[0], "wrong marker")
    marks = row["marks"]
    renderer = row["host"].split("-")[0]
    require(all(host == renderer for _, _, host in marks), "foreign trace")
    build = next(t for t, stage, _ in marks if stage == "build")
    built = next(t for t, stage, _ in marks if stage == "built")
    require(start[1] < build <= built < idle[1], "missing initial build")
    submitted = [t for t, stage, _ in marks if stage == "submitted"]
    require(bool(submitted) == (renderer == "rune"), "submission coverage")
    return dict(total=display - start[0], spawn=spawned[1] - start[1],
                to_build=build - start[1], build=built - build,
                after_build=display - start[0] - (built - start[1]),
                to_submit=submitted[0] - start[1] if submitted else None,
                idle_build=sum(idle[1] <= t < end[1] and stage == "build" for t, stage, _ in marks),
                idle_submit=sum(idle[1] <= t < end[1] for t in submitted) if submitted else None,
                offset_drift=max(offsets) - min(offsets),
                bracket=max(c - a for a, _, c in anchors))


def campaign():
    rows = list(records("launch.jsonl"))
    order = list(itertools.chain.from_iterable(itertools.permutations(HOSTS)))
    require([r["host"] for r in rows] == order, "missing or reordered launches")
    require(len({r["pid"] for r in rows}) == len(rows), "repeated process")
    for a, b in zip(rows, rows[1:]):
        require(a["end"][2] < b["start"][0], "overlapping launches")
    for host in HOSTS:
        data = [phases(row) for row in rows if row["host"] == host]
        for metric in data[0]:
            values = [r[metric] for r in data if r[metric] is not None]
            if values:
                yield [host, metric, len(values), min(values), median(values), max(values)]


if __name__ == "__main__":
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["host", "metric", "n", "min", "median", "max"])
    writer.writerows(campaign())
