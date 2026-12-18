"""Summarize raw nanoseconds as median and nearest-rank p95 milliseconds."""
import csv
import math
from pathlib import Path
from statistics import median
import sys


def read(file):
    with Path(file).open() as stream:
        return list(csv.DictReader(stream))


def describe(values):
    values = sorted(values)
    return f"{median(values)/1e6:.3f} / {values[math.ceil(len(values)*.95)-1]/1e6:.3f}"


for path in sys.argv[1:]:
    rows = read(path)
    arms = sorted({row["arm"] for row in rows})
    assert len({row["components"] for row in rows}) == 1
    print(path, len(rows), "observations,", rows[0]["components"], "components")
    if rows[0]["vm"]:
        for suffix, total in [("", "catalogue"), ("2", "repeat")]:
            fields = [key + suffix for key in ["vm", "load", "compile", "metadata", "preview"]]
            print(total, describe(int(r[total]) for r in rows))
            for field in fields:
                print(field, describe(int(r[field]) for r in rows))
            print("residual", describe(int(r[total])-sum(int(r[f]) for f in fields) for r in rows))
        continue
    for key in ["catalogue", "open", "repeat", "reload", "gallery"]:
        by_arm = {}
        for arm in arms:
            by_arm[arm] = {r["pair"]: int(r[key]) for r in rows if r["arm"] == arm}
            print(key, arm, describe(by_arm[arm].values()))
        control = by_arm["before"]
        for arm, values in by_arm.items():
            if arm == "before":
                continue
            assert values.keys() == control.keys()
            changes = [v - control[p] for p, v in values.items()]
            print(arm, "paired change", describe(changes), "faster", sum(v < 0 for v in changes))
