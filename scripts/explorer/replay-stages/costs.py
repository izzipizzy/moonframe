"""Additional descriptive statistics over verified per-launch evidence."""
import csv
from statistics import median
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import DIR, MAIN, load, regenerate


def rows(file, case, arm):
    with (DIR / file).open() as f:
        return [r for r in csv.DictReader(f) if r["case"] == case and r["arm"] == arm]


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    for file, data in regenerate(*load()).items():
        assert (DIR / file).read_text() == data
    for case in [MAIN, "dense-8-4", "dense-96-1"]:
        for arm in ["serial", "paired"]:
            processes = rows("processes.csv", case, arm)
            samples = rows("samples.csv" if case == MAIN else "controls.csv", case, arm)
            draws = rows("draws.csv", case, arm)
            print(case, arm)
            for metric in ["max_rss_bytes", "footprint_bytes"]:
                print(metric, median(int(p[metric]) for p in processes) / 2**20, "MiB")
            for key in ["hits", "misses"]:
                print(key, [sum(int(row[side + "_" + key]) for side in ["baseline", "candidate"]
                                for row in draws if row["run"] == proc["run"]) for proc in processes])
            for metric in ["replay_us", "reply_us"]:
                print(metric, median(float(s[metric]) for s in samples))
            for stage in ["read", "luau", "setup"]:
                print(stage, median(sum(float(s[side + "_" + stage + "_us"]) for side in
                                         ["baseline", "candidate"]) for s in samples))
