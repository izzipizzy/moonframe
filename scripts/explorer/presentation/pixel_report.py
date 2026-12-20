"""Validate point-in-time color records and compare matched clicks, in microseconds."""

import argparse
import csv
import json
from math import ceil
from pathlib import Path
from statistics import median
import sys

ORDER = (
    ("gpui", "rune", "control", "instant"),
    ("instant", "control", "rune", "gpui"),
    ("rune", "gpui", "instant", "control"),
    ("control", "instant", "gpui", "rune"),
)
PICK_ORDER = (
    ("gpui_quiet", "gpui_active", "rune_active", "rune_quiet"),
    ("rune_quiet", "rune_active", "gpui_active", "gpui_quiet"),
)
MAGENTA = [255, 255, 0, 0, 255, 255]
GREEN = [0, 0, 255, 255, 0, 0]


def crossing(trace, green, picked=False):
    post = trace["post"]
    baseline, *frames = trace["frames"]
    source, destination = (MAGENTA, GREEN) if green else (GREEN, MAGENTA)
    # Picked GPUI windows tint the patch. Keep the recorded pre-click RGB
    # as reference for the first change and retain the original threshold.
    if (len(baseline) != 7 or baseline[1::2] != baseline[2::2]
            or max(abs(a - b) for a, b in zip(baseline[1:], source)) > (20 if picked else 0)):
        raise ValueError("unexpected starting color")
    source = baseline[1:]
    previous = max(post, baseline[0])
    first = broad = threshold = near = None
    for frame in frames:
        t, r0, r1, g0, g1, b0, b1, changed, directed = frame
        if not (t > previous and 0 <= r0 <= r1 <= 255 and 0 <= g0 <= g1 <= 255
                and 0 <= b0 <= b1 <= 255 and 0 <= directed <= changed <= 85):
            raise ValueError("invalid timestamp, color or grid count")
        previous = t
        distance = [abs(a - b) for a, b in zip(frame[1:7], source)]
        if (bool(changed) != (max(distance) > 0) or bool(directed) != (max(distance) >= 4)
                or (max(distance) == min(distance) and changed not in (0, 85))):
            raise ValueError("counts disagree with color extrema")
        if changed and first is None:
            first = t
        if directed >= 43 and broad is None:
            broad = t
        target = (r1 <= 90 and g0 >= 200 and b1 <= 90) if green else (
            r0 >= 190 and g1 <= 90 and b0 >= 190)
        if target and threshold is None:
            threshold = t
        if max(abs(a - b) for a, b in zip(frame[1:7], destination)) <= (20 if picked else 16):
            near = near or t
        else:
            near = None
    if (not all((first, broad, threshold, near))
            or not first <= broad <= threshold <= near <= previous
            or previous - threshold < 250_000):
        raise ValueError("incomplete transition")
    return dict(first=first-post, broad=broad-post, threshold=threshold-post,
                tail=threshold-first, near=near-post)


def runs(rows, order=ORDER):
    sequence = [(block, arm) for block, arms in enumerate(order) for arm in arms]
    if len(rows) != len(sequence):
        raise ValueError("incomplete series")
    samples = {}
    hashes = {}
    pids = set()
    last = 0
    for row, (block, arm) in zip(rows, sequence):
        backend, _, activity = arm.partition("_")
        host = "rune-control" if arm in ("instant", "control") else backend
        if row.get("activity", "") != activity:
            raise ValueError("unexpected activity")
        if row["host"] != host or row["instant"] is not (arm == "instant"):
            raise ValueError("incorrect condition or order")
        digest = row["sha256"]
        if len(digest) != 64 or hashes.setdefault(host, digest) != digest:
            raise ValueError("build changed")
        if row["pid"] in pids or row["x"] != 640 or row["y"] != (116 if host == "gpui" else 84):
            raise ValueError("unexpected process or marker")
        pids.add(row["pid"])
        if len(row["traces"]) != 8:
            raise ValueError("missing clicks")
        for i, trace in enumerate(row["traces"]):
            if trace["post"] <= last or trace["frames"][0][0] <= last:
                raise ValueError("overlapping samples")
            timing = crossing(trace, i % 2 == 0, bool(activity))
            requests = trace.get("requests", [])
            if len(requests) != (3 if activity == "active" else 0):
                raise ValueError("unexpected requests")
            prev = trace["post"]
            for start, sent, end, stale in requests:
                if not prev <= start < sent < end or not isinstance(stale, bool):
                    raise ValueError("invalid request interval")
                prev = end
            last = trace["frames"][-1][0]
            samples.setdefault(arm, {})[block, i] = timing
    if len(set(hashes.values())) != len(hashes):
        raise ValueError("host binaries unexpectedly identical")
    return samples


def compare(samples, pairs):
    for label, left, right in pairs:
        a, b = samples[left], samples[right]
        if a.keys() != b.keys():
            raise ValueError("unmatched trials")
        samples[label] = {k: {m: a[k][m] - b[k][m] for m in a[k]} for k in a}
    for arm, data in samples.items():
        for scope in ("first_click", "warm"):
            for metric in next(iter(data.values())):
                values = sorted(v[metric] for (_, i), v in data.items()
                                if (i == 0) == (scope == "first_click"))
                yield dict(arm=arm, scope=scope, metric=metric, n=len(values),
                           min_us=values[0], median_us=median(values),
                           p95_us=values[ceil(.95 * len(values)) - 1], max_us=values[-1],
                           negative=sum(x < 0 for x in values), zero=values.count(0))


def report(path, output, pick=False):
    rows = [json.loads(line) for line in path.read_text().splitlines()]
    if pick:
        samples = runs(rows, PICK_ORDER)
        pairs = [(h + "_active_minus_quiet", h + "_active", h + "_quiet")
                 for h in ("gpui", "rune")]
    else:
        samples = runs(rows)
        pairs = [("rune_minus_gpui", "rune", "gpui"),
                 ("instant_minus_control", "instant", "control")]
    stats = list(compare(samples, pairs))
    writer = csv.DictWriter(output, fieldnames=stats[0].keys(), lineterminator="\n")
    writer.writeheader()
    writer.writerows(stats)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("recording", type=Path)
    parser.add_argument("--pick", action="store_true")
    args = parser.parse_args()
    report(args.recording, sys.stdout, args.pick)
