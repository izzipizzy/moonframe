"""Replay the quiet click study. All campaign durations are in microseconds."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/frame-delivery"
event = runpy.run_path(str(HERE.parent / "event-delivery/report.py"))
require, manifest = event["require"], event["manifest"]
order = runpy.run_path(str(HERE / "frames.py"))["order"]
FILES = ("pilot.jsonl", "quiet.jsonl")
CELLS = ("rune-now", "gpui-now", "rune-control", "gpui-control")
PAIRS = (("rune-now", "gpui-now"), ("rune-control", "gpui-control"),
         ("rune-now", "rune-control"), ("gpui-now", "gpui-control"))


def records(name):
    return [json.loads(line) for line in (RAW / name).read_text().splitlines()]


def verify():
    guest = manifest(RAW / "guest.sha256")
    previous = manifest(RAW.parent / "event-delivery/guest.sha256")
    for name in ("rune-parallel", "gpui-parallel", "app/main.luau", "run.py", "run_native.py",
                 "measure.py", "first.swift", "trace.swift", "dispatch.py", "Receipt.m",
                 "delivery.py", "Receipt.dylib"):
        require(guest[name] == previous[name], name)
    for path in (HERE / "frames.py", HERE.parent / "launch-memory/run.py",
                 HERE.parent / "startup-dispatch/dispatch.py", HERE.parent / "event-delivery/Receipt.m",
                 HERE.parent / "event-delivery/delivery.py", *(RAW / name for name in FILES)):
        require(hashlib.sha256(path.read_bytes()).hexdigest() == guest[path.name], path.name)
    host = manifest(RAW / "host.sha256")
    for name in ("../../frame-delivery/load.py", "pilot-load.jsonl", "quiet-load.jsonl"):
        require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == host[name], name)
    return guest


def load_window(records):
    require(len(records) >= 2, "missing host boundaries")
    first, last = records[0], records[-1]
    busy = []
    for a, b in zip(records, records[1:]):
        require(a["cores"] == b["cores"] > 0 and a["epoch_us"] < b["epoch_us"], "host order")
        require(a["monotonic_ns"] <= a["end_ns"] < b["monotonic_ns"] <= b["end_ns"],
                "host clock brackets")
        steps = [y - x for x, y in zip(a["ticks"], b["ticks"])]
        require(len(steps) == 4 and min(steps) >= 0 and sum(steps) > 0, "host counters")
        busy.append(100 * (1 - steps[2] / sum(steps)))
    total = [y - x for x, y in zip(first["ticks"], last["ticks"])]
    one = [r["load"][0] for r in records]
    return dict(seconds=(last["monotonic_ns"] - first["monotonic_ns"]) / 1e9,
                cores=first["cores"], min_load=min(one), max_load=max(one),
                busy_percent=100 * (1 - total[2] / sum(total)), max_busy_percent=max(busy))


def linked(row):
    """The capture app packs metadata and patch extrema in a single array per buffer."""
    frames, stamps = row["frames"], row["samples"]
    require(len(stamps) == len(frames) > 1, "unpaired buffer")
    previous = 0
    for i, (f, meta) in enumerate(zip(frames, stamps)):
        serial, tick, numer, denom, pts, scale, epoch, entry, locked, sampled, down, up = meta
        require(serial > previous and tick > 0 and min(numer, denom, scale) > 0 and epoch == 0,
                "stream identity")
        require(tick * numer // (1000 * denom) == f[0], "display metadata")
        require(pts * 1000000 // scale == f[0], "PTS mismatch")
        require(row["start"][0] <= entry <= locked <= sampled <= row["end"][2], "callback order")
        if i:
            require(row["post"] <= down <= up <= entry and meta[-2:] == stamps[1][-2:],
                    "posting boundaries")
            require(stamps[i - 1][9] <= entry, "reversed callbacks")
        else:
            require(down == up == 0 and sampled <= row["post"], "reference sample")
        previous = serial


def intervals(row):
    linked(row)
    timing = event["intervals"](row)
    index = next(i for i, f in enumerate(row["frames"]) if i and f[7])
    display = row["frames"][index][0]
    sample = row["samples"][index]
    entry, locked, sampled, down, up = sample[7:]
    post = row["post"]
    require(post + timing["first"] == display, "different first change")
    require(post + timing["dispatch"] <= entry, "changed buffer before shell")
    timing.update(first_callback=entry - post, display_to_callback=entry - display,
                  callback_to_sample=sampled - entry, post_to_sample=sampled - post,
                  callback_to_lock=locked - entry, lock_to_sample=sampled - locked,
                  dispatch_to_callback=entry - post - timing["dispatch"],
                  pts_offset=sample[4] * 1000000 // sample[5] - display,
                  post_down_cost=down - post, post_up_cost=up - down,
                  prior_display_gap=display - row["frames"][index - 1][0])
    return timing


def validate(rows, blocks, hashes):
    expected = [(b, host, hook) for b in blocks for host, hook in order(b)]
    require(len(rows) == len(expected), "trial count")
    require(len({r["pid"] for r in rows}) == len(rows), "PID reuse")
    data = {}
    previous = 0
    for row, (block, host, hook) in zip(rows, expected):
        require(row["arm"] == row["host"] == host and row["sha256"] == hashes[host], "binary")
        require(row["block"] == block and row["delay_ms"] == 0 and row["hook"] is hook, "condition")
        require("failure" not in row and previous < row["start"][0], "overlap or failure")
        label = host.split("-")[0] + ("-now" if hook else "-control")
        data.setdefault(label, {})[block] = intervals(row)
        previous = row["end"][2]
    return data


def groups():
    hashes = verify()
    for name in ("pilot", "quiet"):
        load_window(records(name + "-load.jsonl"))
    validate(records(FILES[0]), [-1], hashes)
    data = validate(records(FILES[1]), range(6), hashes)
    yield from data.items()
    for left, right in PAIRS:
        yield left + "-minus-" + right, {
            i: {k: v - data[right][i][k] for k, v in metrics.items() if k in data[right][i]}
            for i, metrics in data[left].items()
        }


def campaign():
    for label, samples in groups():
        for metric in samples[0]:
            values = [row[metric] for row in samples.values()]
            yield [label, metric, len(values), min(values), median(values), max(values),
                   sum(v < 0 for v in values)]


def buffers():
    """First changed buffer in each process, preserving acquisition order."""
    data = dict(groups())
    yield ["block", "condition", "pid", "callback_id", "display_us", "pts_value", "pts_scale",
           "callback_us", "sample_us", "previous_id", "previous_display_us",
           "red", "green", "blue", "rune_submits_before_settle", "rune_submits_after_settle",
           "intermediate_buffers", *data["rune-now"][0].keys()]
    for row in records(FILES[1]):
        label = row["arm"].split("-")[0] + ("-now" if row["hook"] else "-control")
        idx = next(i for i, f in enumerate(row["frames"]) if i and f[7])
        stamp = row["samples"][idx]
        timing = data[label][row["block"]]
        changed = row["frames"][idx]
        require(changed[1:7:2] == changed[2:7:2], "nonuniform first patch")
        before = after = None
        if label.startswith("rune"):
            settled = next(t for t, stage, owner in row["marks"] if (stage, owner) == ("settled", "shell"))
            submissions = [t for t, stage, owner in row["marks"] if (stage, owner) == ("submitted", "rune")]
            before = sum(t < settled for t in submissions)
            after = len(submissions) - before
        intermediate = sum(f[0] < row["post"] + timing["exact"] for f in row["frames"][idx:])
        yield [row["block"], label, row["pid"], stamp[0], changed[0], stamp[4],
               stamp[5], stamp[7], stamp[9], row["samples"][idx - 1][0], row["frames"][idx - 1][0],
               *changed[1:7:2], before, after, intermediate, *(timing.get(k) for k in data["rune-now"][0])]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--buffers", action="store_true")
    mode.add_argument("--load", action="store_true")
    args = parser.parse_args()
    writer = csv.writer(sys.stdout, lineterminator="\n")
    if args.load:
        verify()
        print(json.dumps(load_window(records("quiet-load.jsonl")), indent=2))
    elif args.buffers:
        writer.writerows(buffers())
    else:
        writer.writerow(["condition", "metric", "n", "min", "median", "max", "negative"])
        writer.writerows(campaign())
