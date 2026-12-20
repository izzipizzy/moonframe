"""Timing diagnostics from regenerated tables. Keep every observation."""
import csv
import io
from pathlib import Path
from statistics import mean, median
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import HOSTS, METRICS, RAW, records, regenerate


def diagnostics(directory):
    tables = regenerate(directory)
    for name, contents in tables.items():
        assert (directory / name).read_text() == contents

    def subset(name, host):
        return [s for s in csv.DictReader(io.StringIO(tables[name + ".csv"])) if s["host"] == host]

    def distribution(name, data):
        print(name, "n min median max positive", len(data), *(round(v, 4) for v in
              (min(data), median(data), max(data))), sum(v > 0 for v in data))

    events = records(directory, "first") + records(directory, "second")
    for host in HOSTS:
        print(host)
        distribution("load_1m", [e["load"][0] for e in events if e["host"] == host])
        clocks = subset("calibration", host)
        print("timebases", sorted({(s["numerator"], s["denominator"]) for s in clocks}))
        distribution("width_ns", [float(s["width_ns"]) for s in clocks])
        distribution("outside_ns", [float(s["outside_ns"]) for s in clocks])
        rows = subset("samples", host)
        warm = [r for r in rows if r["phase"] == "warm"]
        distribution("all_callback_display_us", [float(s["callback_display_us"]) for s in rows])
        distribution("warm_callback_display_us", [float(s["callback_display_us"]) for s in warm])
        distribution("switch_us", [float(s["switch_us"]) for s in warm])
        distribution("click_post_span_us", [(receipt[3]-receipt[2])*e["ready"][0]/(1000*e["ready"][1])
                     for e in events if e["host"] == host for receipt, _ in e["clicks"]])
        deltas = subset("deltas", host)
        for field in (*METRICS, "post_end", "switch"):
            key = field + "_us"
            distribution(key + " delta", [float(s[key]) for s in deltas])
            print("mean saved", key, round(mean(float(s[key]) for s in deltas), 4))
            if field != "post_end":
                hi = max(warm, key=lambda s: float(s[key]))
                print("max warm", key, hi[key], hi["arm"], hi["launch"], hi["draw"])
        by_id = {(s["launch"], s["draw"]): s for s in warm}
        for ref in ("post_us", "read_end_us"):
            effects = []
            for launch in range(1, 9):
                differences = []
                for pair in deltas:
                    if pair["launch"] == str(launch):
                        a, b = (by_id[(str(launch), pair[k])] for k in ("a_draw", "b_draw"))
                        differences.append((float(a["callback_us"])-float(a[ref])) -
                                           (float(b["callback_us"])-float(b[ref])))
                effects.append(median(differences))
            distribution(ref+" to verified callback saved us", effects)
        for field in ("read", "combined", "post_end"):
            earlier = [s for s in deltas if float(s[field + "_us"]) > 0]
            total = [float(s["total_us"]) for s in earlier]
            print("when faster", field, "marker earlier/tied/later",
                  sum(x > 0 for x in total), total.count(0), sum(x < 0 for x in total))
        for metric in ("read", "total"):
            group = [row for row in subset("launches", host) if row["metric"] == metric]
            for key in ("reduction_pct", "saved_us"):
                leave_one_out = [median(float(r[key]) for r in group if r != skip) for skip in group]
                print(metric, key, "omit one launch range", min(leave_one_out), max(leave_one_out))
                for first in "AB":
                    start = [float(r[key]) for r in group if r["first"] == first]
                    print(first, "first median", key, round(median(start), 4))
        for selected in ("1", "2"):
            for key in ("read_us", "total_us"):
                values = [median(float(p[key]) for p in deltas
                                 if p["selected"] == selected and p["launch"] == str(i))
                          for i in range(1, 9)]
                print("selection", selected, "paired savings", key, round(median(values), 4))


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    diagnostics(Path(sys.argv[1]) if len(sys.argv) == 2 else RAW)
