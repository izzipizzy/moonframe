"""Additional diagnostics from the reconstructed trials, including the controls."""
import csv
import io
from pathlib import Path
from statistics import mean, median
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import RAW, BINS, regenerate, records, halves


def analysis(directory):
    tables = regenerate(directory)
    for name, body in tables.items():
        assert body == (directory/name).read_text()

    def table(name, host):
        return [r for r in csv.DictReader(io.StringIO(tables[name+".csv"])) if r["host"] == host]

    def range_of(key, values):
        print(key, "n/median/q1/q3/min/max/positive",
              *(round(v,3) for v in halves(values)), sum(v>0 for v in values))

    events = records(directory,"first") + records(directory,"second")
    for host in BINS:
        print(host)
        range_of("load", [e["load"][0] for e in events if e["host"]==host])
        cov = [s for s in table("coverage",host) if s["batch"] in ("first","second")]
        print("sums", {key:sum(int(x[key]) for x in cov) for key in list(cov[0])[5:]})
        for phase in ("settle","warm"):
            windows = [row for row in table("intervening",host) if row["phase"] == phase and row["end_to_tag"]]
            for field in ("post_to_end","end_to_tag"):
                counts = [int(row[field]) for row in windows]
                print(phase, field, "events, nonempty, largest",
                      sum(counts), sum(n>0 for n in counts), max(counts, default=None))
        cal = table("calibration",host)
        for field in ("width_ns","outside_ns"):
            range_of(field,[float(x[field]) for x in cal])
        warm = [s for s in table("samples",host) if s["phase"]=="warm" and s["commit_us"]]
        results = table("deltas",host)
        for field in ("hook_us","call_us","complete_us","read_commit_us",
                      "post_commit_us","commit_marker_us","commit_callback_us",
                      "callback_display_us","total_us"):
            range_of(field,[float(x[field]) for x in warm])
        for name in ("read_us","combined_us","post_end_us","post_commit_us"):
            wins = [x for x in results if float(x[name])>0]
            print("conditional", name,len(wins),"earlier commit/marker",
                  sum(float(x["post_commit_us"])>0 for x in wins),
                  sum(float(x["total_us"])>0 for x in wins))
        for key in ("post_end_us","read_commit_us","post_commit_us","commit_marker_us","total_us"):
            print(key,"mean savings",round(mean(float(x[key]) for x in results),3))
        for key in ("read_us","read_commit_us","post_commit_us","total_us"):
            for group in ("order","target_ns","selected"):
                for value in sorted({row[group] for row in results}):
                    idx = [r for r in results if r[group]==value]
                    values = [median(float(x[key]) for x in idx if x["launch"]==launch)
                              for launch in sorted({r["launch"] for r in idx})]
                    print(key, group, value, "process median saved",round(median(values),3),
                          "wins",sum(x>0 for x in values))
        for row in table("summary",host):
            if row["field"] == "saved_us":
                print(row["metric"],"saved_us, quartiles, wins",
                      *(round(float(row[k]),3) for k in ("median","q1","q3","positive")))


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    analysis(Path(sys.argv[1]) if len(sys.argv)>1 else RAW)
