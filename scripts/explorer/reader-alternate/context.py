"""Describe order, extrema and sensitivity from the checked observations."""
import csv
import io
from math import ceil
from pathlib import Path
from statistics import median
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import HOSTS, METRICS, RAW, records, regenerate


def main(directory):
    tables = regenerate(directory)
    for name, contents in tables.items():
        assert (directory / name).read_text() == contents

    def subset(name, host):
        return [s for s in csv.DictReader(io.StringIO(tables[name + ".csv"])) if s["host"] == host]

    events = records(directory, "first") + records(directory, "second")
    for host in HOSTS:
        loads = [e["load"][0] for e in events if e["host"] == host]
        print(host, "load_1m", min(loads), max(loads))
        draws = subset("samples", host)
        for metric in METRICS:
            group = [s for s in subset("launches", host) if s["metric"] == metric]
            pairs = [s for s in subset("pairs", host) if s["metric"] == metric]
            warm = [s for s in draws if s["phase"] == "warm"]
            key = metric + "_us"
            hi = max(warm, key=lambda row: float(row[key]))
            for arm in "AB":
                times = sorted(float(s[key]) for s in warm if s["arm"] == arm)
                print(metric, arm, "pooled warm p95 nearest rank and max us", times[ceil(len(times)*0.95)-1], times[-1],
                      "above 1/120 s", sum(x > 1e6/120 for x in times))
            ratios = [100*(1-float(s["candidate_us"])/float(s["baseline_us"])) for s in group]
            print(metric, "max warm us", hi[key], hi["launch"], hi["draw"], hi["arm"],
                  "positive pairs", sum(float(s["reduction_pct"]) > 0 for s in pairs),
                  "median ratio-of-medians %", round(median(ratios), 3))
            for arm in ("A", "B"):
                first = [float(s["reduction_pct"]) for s in group if s["first"] == arm]
                cold = [float(s[key]) for s in draws if s["phase"] == "cold" and s["arm"] == arm]
                print(arm, "first, median warm reduction %", round(median(first), 3),
                      "cold median us", median(cold))
            for selected in ("1", "2"):
                values = [median(float(p["reduction_pct"]) for p in pairs
                                 if p["selected"] == selected and p["launch"] == s["launch"])
                          for s in group]
                print("selection", selected, "warm reduction %", round(median(values), 3))
            leave_one_out = [median(float(s["reduction_pct"]) for s in group if s != skip)
                             for skip in group]
            print("leave-one-launch-out range", min(leave_one_out), max(leave_one_out))


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    main(Path(sys.argv[1]) if len(sys.argv) == 2 else RAW)
