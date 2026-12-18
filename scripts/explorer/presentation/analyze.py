"""Validate the paired guest recordings and report signed within-pair changes."""

import argparse
import csv
import json
from math import ceil
from pathlib import Path
import re
from statistics import median
import sys


def observations(row):
    previous = row["idle_end_us"]
    # A display timestamp can lead callback delivery. Leave 100 ms of slack
    # on the settle delay, which starts after the marker callback and grant check.
    if not (0 < row["start_us"] < row["visible_us"] < row["idle_start_us"]
            and row["idle_start_us"] - row["visible_us"] >= 900_000
            and previous - row["idle_start_us"] >= 2_000_000):
        raise ValueError("startup or idle interval missing")
    if row["x"] != 640 or not 8 <= row["y"] < 712:
        raise ValueError("marker outside screen")
    durations = []
    for post, visible in row["clicks_us"]:
        if not previous < post < visible:
            raise ValueError("non-monotonic event")
        durations.append(visible - post)
        previous = visible
    if len(durations) != 6:
        raise ValueError("expected six complete transitions")
    result = dict(startup_us=[row["visible_us"] - row["start_us"]],
                  first_us=durations[:1], warm_us=durations[1:],
                  idle_us=[row["idle_end_us"] - row["idle_start_us"]])
    for counter in ("interrupt", "package"):
        start, end = row[counter]
        if not 0 <= start <= end:
            raise ValueError("invalid wakeup counter")
        result[counter] = [end - start]
    return result


def summarize(rows):
    if len(rows) != 16:
        raise ValueError("expected four pairs per backend")
    samples = {}
    hashes = {}
    pids = set()
    locations = {}
    last = 0
    for i, row in enumerate(rows):
        host = row["host"]
        pair = i // 2
        if host != ("gpui", "rune", "rune", "gpui", "rune", "gpui", "gpui", "rune")[pair]:
            raise ValueError("incorrect host order")
        if row["inspection"] is not bool((i % 2) ^ (pair % 2)):
            raise ValueError("incorrect grant order")
        if locations.setdefault(host, row["y"]) != row["y"]:
            raise ValueError("target moved between runs")
        digest = row["sha256"]
        if not re.fullmatch("[0-9a-f]{64}", digest) or hashes.setdefault(host, digest) != digest:
            raise ValueError("binary changed during run")
        if row["pid"] in pids or row["start_us"] <= last:
            raise ValueError("process repeated or overlapping")
        pids.add(row["pid"])
        for metric, values in observations(row).items():
            arms = samples.setdefault((host, metric), {"read": [], "inspect": []})
            arms["inspect" if row["inspection"] else "read"].extend(values)
        last = row["clicks_us"][-1][-1]
    if len(set(hashes.values())) != len(hashes):
        raise ValueError("identical executables for both backends")
    for (host, metric), arms in samples.items():
        arms["inspect_minus_read"] = [b - a for a, b in zip(arms["read"], arms["inspect"])]
        for arm, values in arms.items():
            yield dict(host=host, metric=metric, arm=arm, n=len(values),
                       minimum=min(values), median=median(values),
                       p95=sorted(values)[ceil(.95 * len(values)) - 1], maximum=max(values),
                       total=sum(values), negative=sum(v < 0 for v in values))


def report(path, output):
    rows = [json.loads(line) for line in path.read_text().splitlines()]
    stats = list(summarize(rows))
    writer = csv.DictWriter(output, fieldnames=stats[0].keys(), lineterminator="\n")
    writer.writeheader()
    writer.writerows(stats)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("recording", type=Path)
    report(parser.parse_args().recording, sys.stdout)
