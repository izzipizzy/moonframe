"""Additional descriptive checks at the process and six-launch block levels."""
from pathlib import Path
import csv
from statistics import median
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import load, RAW, regenerate


def rows(name):
    with (RAW / name).open() as table:
        return list(csv.DictReader(table))


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    for name, text in regenerate(*load(RAW)).items():
        assert (RAW / name).read_text() == text
    warm = [s for s in rows("samples.csv") if s["phase"] == "warm"]
    processes = rows("processes.csv")
    load1 = [float(s[k]) for s in rows("launches.csv") for k in ("start_1m", "end_1m")]
    print("one-minute load", min(load1), max(load1))
    print("warm pairs slower or tied", sum(float(row["reduction_pct"]) <= 0 for row in warm), len(warm))
    saves = [median(float(s["baseline_us"])-float(s["candidate_us"])
                    for s in warm if s["process"] == row["process"]) for row in processes]
    print("per-process median saved us", median(saves), "range", min(saves), max(saves))
    blocks = [median(float(row["reduction_pct"]) for row in processes
                     if (int(row["process"])-1)//6 == block) for block in range(8)]
    print("adjacent six-launch block medians in %", blocks)
    gap = [float(s["ba_pct"])-float(s["ab_pct"]) for s in processes]
    print("BA minus AB median in percentage points", median(gap))
    print("longest individual warm draw us", max(max(float(x["first_us"]), float(x["second_us"]))
                                                for x in warm))
