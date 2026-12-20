"""Describe matched runs, controls, load and memory from verified evidence."""
import csv
from pathlib import Path
import sys
from statistics import median

sys.path.insert(0, str(Path(__file__).resolve().parent))
from verify_reader import ARMS, DIR, MAIN, load, regenerate


def rows(file):
    with (DIR / file).open() as f:
        return list(csv.DictReader(f))


def describe():
    for file, data in regenerate(*load()).items():
        assert (DIR / file).read_text() == data
    for name in ("samples.csv", "clean.csv", "controls.csv"):
        pool = rows(name)
        for case in sorted(set(s["case"] for s in pool)):
            print(name, case)
            group = [s for s in pool if s["case"] == case]
            for key in ("capture_us", "replay_us", "reply_us", "read_us", "fields_us", "tables"):
                if key in group[0]:
                    a, b = [median(float(s[key]) for s in group if s["arm"] == arm) for arm in ARMS]
                    print(key, a, b, "reduction %", round(100*(1-b/a), 2))
            medians = [median(float(s["replay_us"]) for s in group if int(s["run"]) == n)
                       for n in range(1, max(int(s["run"]) for s in group)+1)]
            by_run = {int(s["run"]): s["arm"] for s in group}
            diffs = []
            for i in range(0, len(medians), 2):
                pair = {by_run[j+1]: medians[j] for j in [i, i+1]}
                diffs.append(round(pair["baseline"] - pair["candidate"], 3))
            print("paired process medians baseline-candidate us", diffs)
            for phase in ("stale", "apply", "undo"):
                print(phase, [median(float(s["replay_us"]) for s in group
                                     if s["arm"] == arm and s["phase"] == phase) for arm in ARMS])
    processes = rows("processes.csv")
    load_avg = [float(r[k]) for r in processes for k in ("start_1m", "end_1m")]
    print("load", min(load_avg), max(load_avg))
    for arm in ARMS:
        group = [p for p in processes if p["case"] == MAIN and p["profile"] == "clean" and p["arm"] == arm]
        for key in ("footprint_bytes", "max_rss_bytes"):
            print(arm, key, median(int(p[key]) for p in group)/2**20, "MiB")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    describe()
