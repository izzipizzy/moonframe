"""Match Explorer VM clicks by host order and opening index, without touching a display."""

import argparse
import csv
from math import ceil
from pathlib import Path
from statistics import median
import sys

from windows import BUILDS, HOSTS, collect, events, only

RAW = Path(__file__).resolve().parent / "raw"
STUDIES = ("windows", "latency", "reader/vm")


def pairs(folder):
    """Join before-a to after-b and before-b to after-a to preserve host order."""
    samples = list(collect(folder, trace=False))
    clocks = [s["posted_us"] - s["uptime_us"] for s in samples]
    if max(clocks) - min(clocks) > 2000:
        raise ValueError(f"{folder}: mismatched wall and uptime clocks")

    end = 0
    matched = {}
    for i, batch in enumerate(BUILDS):
        order = HOSTS if i % 2 == 0 else HOSTS[::-1]
        for host in order:
            for s in samples:
                if (s["host"], s["batch"]) != (host, batch):
                    continue
                if s["uptime_us"] <= end or s["pts_us"] != s["display_us"]:
                    raise ValueError(f"{folder}/{host}-{batch}: overlapping, reordered or split clocks")
                end = s["display_us"]
                key = order[0], s["sample"]
                row = matched.setdefault(key, dict(first=order[0], sample=s["sample"]))
                prefix = f"{batch.split('-')[0]}_{host}"
                row[prefix + "_post_us"] = s["uptime_us"]
                row[prefix + "_visible_us"] = s["visible_us"]
    for row in matched.values():
        for host in HOSTS:
            row[f"{host}_delta_us"] = row[f"after_{host}_visible_us"] - row[f"before_{host}_visible_us"]
        for side in ("before", "after"):
            row[f"{side}_gap_us"] = row[f"{side}_gpui_visible_us"] - row[f"{side}_rune_visible_us"]
        yield row


def context(folder):
    """Bound the initial provider interval and count records before either posted click."""
    traced = list(collect(folder, trace=True))
    stop = min(s["posted_us"] for s in traced)
    start = stop - 2_000_000
    for host in HOSTS:
        first = next(s for s in traced if s["host"] == host)
        log = list(events((folder / f"{host}.log").read_text().splitlines()))
        pre = [r for r in log if int(r["at_us"]) < stop]
        initial = [r for r in pre if r.get("scope") == "files"]
        times = {}
        for stage in ("started", "ready", "published", "accepted", "applied"):
            event = only(initial, stage)
            if (event["request"], event["generation"], event["dispatch"], event["worker"]) != (
                "1", "1", "None", first["worker"]
            ):
                raise ValueError(f"{folder}/{host}: inconsistent initial worker")
            times[stage] = int(event["at_us"])
        if list(times.values()) != sorted(times.values()) or times["applied"] >= start:
            raise ValueError(f"{folder}/{host}: invalid startup interval")
        recent = [r for r in pre if int(r["at_us"]) >= start]
        yield dict(host=host, **{f"{stage}_us": t for stage, t in times.items()},
                   provider_us=times["applied"] - times["started"], interval_start_us=start,
                   interval_end_us=stop, records=len(recent),
                   stages=" ".join(r["stage"] for r in recent))


def summarize(rows):
    warm = [r for r in rows if r["sample"]]
    for field in ("before_gpui_visible_us", "before_rune_visible_us", "before_gap_us",
                  "after_gpui_visible_us", "after_rune_visible_us", "after_gap_us",
                  "gpui_delta_us", "rune_delta_us"):
        values = sorted(r[field] for r in warm)
        yield dict(metric=field, n=len(values), p50_us=median(values),
                   p95_us=values[ceil(0.95 * len(values)) - 1], max_us=max(values),
                   negative=sum(v < 0 for v in values), over_8330=sum(v > 8330 for v in values),
                   **{f"{host}_first_p50_us": median(r[field] for r in warm if r["first"] == host)
                      for host in HOSTS})


def analyze(mode, folder=None):
    studies = [folder] if folder else [RAW / name for name in STUDIES]
    for path in studies:
        if mode == "context":
            if not folder and path == RAW / "reader/vm":
                continue  # No matching startup logs in this archive.
            rows = context(path)
        else:
            rows = list(pairs(path))
            if mode == "summary":
                rows = summarize(rows)
        for row in rows:
            yield dict(study=path.name if folder else path.relative_to(RAW).as_posix(), **row)


def write(mode, folder, output):
    rows = list(analyze(mode, folder))
    writer = csv.DictWriter(output, fieldnames=rows[0].keys(), lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("pairs", "summary", "context"))
    parser.add_argument("folder", type=Path, nargs="?", help="one new two-window recording directory")
    args = parser.parse_args()
    write(args.mode, args.folder, sys.stdout)
