"""Replay complete guest traces and contrast the same blocks. Times are microseconds."""
import csv
import hashlib
import json
from math import ceil
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/first-click"
blocks = runpy.run_path(str(HERE / "blocks.py"))
pixels = runpy.run_path(str(HERE.parent / "presentation/pixel_report.py"))
ARMS, order = blocks["ARMS"], blocks["order"]
GREEN, crossing = pixels["GREEN"], pixels["crossing"]

HOST = dict(gpui="gpui", rune="rune", defer="rune", control="rune-control", instant="rune-control")


def require(ok, detail):
    if not ok:
        raise ValueError(detail)


def timing(row):
    post = row["post"]
    display, x, y = row["marker"]
    frames = row["frames"]
    anchors = [row[k] for k in ("start", "callback", "request", "end")]
    require(all(a <= c for a, _, c in anchors), "anchor reversed")
    for a, b in zip(anchors, anchors[1:]):
        require(a[2] <= b[0] and a[1] <= b[1], "anchor order")
    require(x == 640 and 0 < y < 720 and anchors[0][0] < display <= frames[0][0],
            "unexpected reference")
    require(anchors[2][0] <= post < anchors[-1][0], "post order")
    result = crossing(row, True)
    require(frames[-1][0] - post >= result["threshold"] + 650000, "insufficient coverage")
    changed = [f for f in frames[1:] if f[7]]
    exact = None
    for f in frames[1:]:
        exact = (exact or f[0]) if f[1:7] == GREEN else None
    result["first_count"] = changed[0][7]
    result["first_directed"] = changed[0][8]
    result["exact"] = exact - post if exact else None
    result["reference_lead"] = frames[0][0] - post
    result["marker_to_post"] = post - display
    result["launch_to_first"] = post - anchors[0][0] + result["first"]
    result["launch_to_threshold"] = post - anchors[0][0] + result["threshold"]
    offsets = [wall - (a + c) / 2 for a, wall, c in anchors]
    result["drift"] = max(offsets) - min(offsets)
    result["bracket"] = max(c - a for a, _, c in anchors)
    # Use the bracket just before asking the observer to click.
    offset = offsets[2]
    marks = row["marks"]
    renderer = "gpui" if row["arm"] == "gpui" else "rune"
    sends = [t for t, k, who in marks if k == "send" and who == "shell"]
    settles = [t for t, k, who in marks if k == "settled" and who == "shell"]
    require(len(sends) == len(settles) == 1 and sends[0] <= settles[0], "shell receipt")
    end_build = next(t for t, k, who in marks if k == "built" and who == renderer and t >= settles[0])
    result["dispatch"] = sends[0] - offset - post
    result["settle"] = settles[0] - sends[0]
    result["built"] = end_build - offset - post
    require(0 <= result["dispatch"] <= result["built"], "dispatch order")
    if renderer == "rune":
        submitted = [t for t, k, who in marks if k == "submitted" and who == renderer and t >= end_build]
        result["submit"] = submitted[0] - offset - post
        result["submit_to_first"] = result["first"] - result["submit"]
        result["submit_to_threshold"] = result["threshold"] - result["submit"]
        result["submissions"] = len(submitted)
    return result


def series(name, orders, delay=0):
    hashes = {p: sha for sha, p in (line.split() for line in (RAW / "host.sha256").read_text().splitlines())}
    rows = [json.loads(s) for s in (RAW / name).read_text().splitlines()]
    sequence = [(b, arm) for b, arms in enumerate(orders) for arm in arms]
    require(len(rows) == len(sequence), name)
    samples = {arm: {} for arm in ARMS}
    pids = set()
    previous = 0
    for row, (block, arm) in zip(rows, sequence):
        require(row["arm"] == arm and row["delay_ms"] == delay, "unexpected condition")
        require(row["host"] == HOST[arm] and row["sha256"] == hashes[HOST[arm]], "build mismatch")
        require(row["pid"] not in pids and row["start"][0] > previous, "overlap or reused process")
        pids.add(row["pid"])
        previous = row["end"][2]
        samples[arm][block] = timing(row)
    return samples


def distributions(name, samples):
    for left, right in (("instant", "control"), ("control", "defer"), ("defer", "gpui"),
                        ("rune", "gpui"), ("defer", "rune"), ("instant", "gpui")):
        if not samples[left] or not samples[right]:
            continue
        require(samples[left].keys() == samples[right].keys(), "unpaired blocks")
        pairs = {}
        for block, a in samples[left].items():
            b = samples[right][block]
            pairs[block] = {k: a[k] - b[k] if a[k] is not None and b[k] is not None else None
                            for k in a if k in b}
        samples[left + "-minus-" + right] = pairs
    for arm, data in samples.items():
        if not data:
            continue
        for metric in next(iter(data.values())):
            values = sorted(r[metric] for r in data.values() if r[metric] is not None)
            if values:
                n = len(values)
                yield [name, arm, metric, n, min(values), median(values), values[ceil(.95 * n) - 1],
                       max(values), sum(v < 0 for v in values), values.count(0)]


def campaign():
    local = (RAW / "host.sha256").read_text()
    require((RAW / "guest.sha256").read_text().startswith(local), "guest mismatch")
    for file in ("run.py", "blocks.py"):
        require(hashlib.sha256((HERE / file).read_bytes()).hexdigest() in local, file)
    yield from distributions("pilot", series("pilot.jsonl", [ARMS]))
    yield from distributions("now", series("now.jsonl", [order(b) for b in range(10)]))
    yield from distributions("later", series("later.jsonl", [order(b) for b in range(5)], 1000))


if __name__ == "__main__":
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["series", "arm", "metric", "n", "min", "median", "p95", "max", "negative", "zero"])
    writer.writerows(campaign())
