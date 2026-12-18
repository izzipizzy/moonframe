"""Post-run dispersion diagnostic. No observations are corrected or excluded."""
import csv
from statistics import correlation, median
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import HOSTS, ARMS, RAW, regenerate


def main():
    if not __debug__:
        raise SystemExit("enable assertions")
    for name, data in regenerate(RAW).items():
        assert (RAW / name).read_text() == data
    with (RAW / "samples.csv").open() as file:
        rows = [s for s in csv.DictReader(file) if s["phase"] == "warm"]
    for host in HOSTS:
        times = []
        for arm in ARMS:
            arm_rows = [s for s in rows if (s["host"], s["arm"]) == (host, arm)]
            runs = sorted({int(s["run"]) for s in arm_rows})
            draws = [[s for s in arm_rows if int(s["run"]) == n] for n in runs]
            intervals = [[median(float(s[metric]) for s in group) for metric in ("view_us", "read_us")]
                         for group in draws]
            times.extend(intervals)
            views = [v for v, _ in intervals]
            print(host, arm, "median view us", median(views), "range", min(views), max(views),
                  "reader samples >8.33ms", sum(float(s["read_us"]) > 8330 for s in arm_rows),
                  "of", len(arm_rows))
        print(host, "n", len(times), "view vs read correlation", correlation(*zip(*times)))


if __name__ == "__main__":
    main()
