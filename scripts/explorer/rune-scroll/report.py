"""Check every recorded replay, including idle, and summarize whole moving frames."""

from collections import defaultdict
import csv
from math import ceil
from pathlib import Path
from statistics import median
import sys

from run import VARIANTS


def table(folder, name):
    with (folder / f"{name}.csv").open() as f:
        result = defaultdict(list)
        for row in csv.DictReader(f):
            result[row.pop("variant")].append(row)
    return result


def stats(values):
    return tuple(round(v / 1e6, 4) for v in (median(values), sorted(values)[ceil(.95 * len(values)) - 1]))


def report(folder):
    visible, scene, clicks, stop = (table(folder, name) for name in ("visible", "scene", "click", "stop"))
    for mode in VARIANTS:
        early = mode.startswith("early-")
        reference = "early-keyed" if early else "keyed"
        rows = visible[mode]
        assert [int(r["frame"]) for r in rows] == list(range(len(rows)))
        assert len(rows) >= 210
        assert rows[:209] == visible[reference][:209]
        lost = [int(r["frame"]) for r in rows if r["absent_rows"]]
        assert lost == ([] if early else [84, 92, 100, 116, 124, 132, 140, 175])
        assert [(r["frame"], r["expected"], r["y"]) for r in clicks[mode]] == [
            (r["frame"], r["expected"], r["y"]) for r in clicks["eager"]
        ]
        assert [int(r["frame"]) for r in clicks[mode] if not int(r["effects"])] == lost
        if not early:
            assert stop[mode] == [{"frame": "84", "idle": "true", "pending_refill": "true"}]
        different = []
        assert len(scene[mode]) == len(rows)
        for a, b in zip(scene[mode][:209], scene[reference][:209], strict=True):
            assert all(a[k] == b[k] for k in ("frame", "instances", "labels")), (mode, a, b)
            if a["paint"] != b["paint"]:
                different.append(int(a["frame"]))
        print(mode, "paint differences vs keyed", len(different), "clicks", len(clicks[mode]),
              "gaps", len(lost), "post-wheel frames", len(rows) - 209)
    if not (folder / "raw.csv").exists():
        return
    samples = table(folder, "raw")
    for mode in VARIANTS:
        batches = defaultdict(list)
        for row in samples[mode]:
            batches[int(row["round"])].append(row)
        assert set(batches) == set(range(len(VARIANTS) + 1))
        times, totals, refills = [], [], []
        for batch, steps in batches.items():
            assert len(steps) == len(visible[mode]) - 1 and steps[-1]["idle"] == "1"
            for row, observed in zip(steps, visible[mode][1:], strict=True):
                assert row["frame"] == observed["frame"] and row["offset"] == observed["offset"]
                assert int(row["ns"]) > 0
            motion = steps[:208]
            assert all(int(row["delta"]) != 0 for row in motion)
            work = tuple(sum(int(r[k]) for r in motion) for k in ("views", "commits", "builds"))
            if not batch:
                counts = work
                continue
            assert counts == work
            values = [int(r["ns"]) for r in motion]
            times.extend(values)
            totals.append(sum(values))
            refills.extend(ns for ns, old, new in zip(values, visible[mode][:208], visible[mode][1:209], strict=True)
                           if old["start"] != new["start"])
        print(mode, "views/commits/builds", counts, "frame", stats(times),
              "refills", len(refills) // len(totals), stats(refills),
              "total", stats(totals), "max ms", max(times) / 1e6)


if __name__ == "__main__":
    report(Path(sys.argv[1]))
