"""Check native receipts and guest pixels. Intervals and signed deltas are microseconds."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/event-delivery"
prior = runpy.run_path(str(HERE.parent / "startup-dispatch/report.py"))
require = prior["require"]
HOSTS = ("rune", "gpui")
CONDITIONS = ("now", "later", "control")
CELLS = [host + "-" + variant for variant in CONDITIONS for host in HOSTS]
FILES = ("pilot.jsonl", "blocks-a.jsonl", "blocks-b.jsonl", "repeat-1.jsonl")


def manifest(path):
    return {p: sha for sha, p in (line.split() for line in path.read_text().splitlines())}


def verify():
    hashes = manifest(RAW / "guest.sha256")
    pinned = manifest(RAW.parent / "startup-dispatch/guest.sha256")
    for name, digest in pinned.items():
        if not name.endswith(".jsonl") and name != "dispatch_trial.py":
            require(hashes[name] == digest, "changed stage: " + name)
    for path in [HERE / "Receipt.m", HERE / "delivery.py", HERE.parent / "startup-dispatch/dispatch.py",
                 HERE.parent / "launch-memory/run.py", *(RAW / name for name in FILES)]:
        require(hashlib.sha256(path.read_bytes()).hexdigest() == hashes[path.name], path.name)
    return hashes


def intervals(row):
    result = prior["intervals"](row)
    events = row["receipts"]
    if not row["hook"]:
        require(not events, "unexpected control receipt")
        return result
    require(len(events) == 4, "missing app or window event")
    offsets = []
    for i, (pid, layer, up, count, _, start, wall, bracket, end) in enumerate(events):
        require(pid == row["pid"] and count == 1 and (layer, up) == divmod(i, 2), "identity")
        require(row["post"] <= start <= bracket <= end <= row["end"][0], "event order")
        offsets.append(wall - (start + bracket) / 2)
    down, up, window_down, window_up = events
    for app, window in ((down, window_down), (up, window_up)):
        require(app[4] == window[4] and app[5] <= window[5] <= window[8] <= app[8], "window scope")
    require(down[8] <= up[5], "overlapping events")
    a, b, c = row["request"]
    offset = b - (a + c) / 2
    sent = row["post"] + result["dispatch"]
    # Keep signed return intervals. Shell sends can occur inside sendEvent:.
    result.update(
        post_to_down=down[5] - row["post"], down_to_up=up[5] - down[5],
        up_to_dispatch=sent - up[5], down_to_dispatch=sent - down[5],
        down_to_window=window_down[5] - down[5], up_to_window=window_up[5] - up[5],
        app_down=down[8] - down[5], app_up=up[8] - up[5],
        window_down=window_down[8] - window_down[5], window_up=window_up[8] - window_up[5],
        up_return_to_dispatch=sent - up[8], between_events=up[5] - down[8],
        receipt_bracket=max(e[7] - e[5] for e in events),
        offset_error=max(abs(o - offset) for o in offsets),
    )
    return result


def records(name):
    return [json.loads(line) for line in (RAW / name).read_text().splitlines()]


def order(block):
    if block == -1:
        return CELLS[:2]
    return [CELLS[(block + step) % len(CELLS)] for step in (0, 1, -1, 2, -2, 3)]


def validate(rows, blocks, hashes, *, original=False):
    expected = [(b, label) for b in blocks for label in order(b)]
    require(len(rows) == len(expected), "incomplete run")
    require(len({r["pid"] for r in rows}) == len(rows), "repeated PID")
    previous = 0
    data = {}
    for row, (block, label) in zip(rows, expected):
        renderer, variant = label.split("-")
        host = renderer + "-parallel"
        require(row["arm"] == row["host"] == host and row["sha256"] == hashes[host], "build")
        require(row["block"] == block and row["hook"] is (variant != "control")
                and row["delay_ms"] == (1000 if variant == "later" else 0), "condition")
        require("failure" not in row and previous < row["start"][0], "failed or overlapping launch")
        if not (original and block == 1 and label == "gpui-now"):
            data.setdefault(label, {})[block] = intervals(row)
        previous = row["end"][2]
    return data


def rejected_block(hashes):
    original = [r for r in records("blocks-a.jsonl") if r["block"] == 1]
    require(len(original) == len(CELLS), "missing original block")
    rejected = original[0]
    require(rejected["arm"] == rejected["host"] == "gpui-parallel"
            and rejected["sha256"] == hashes["gpui-parallel"]
            and rejected["hook"] and rejected["delay_ms"] == 0, "unexpected rejection")
    try:
        intervals(rejected)
    except ValueError as exc:
        require(str(exc) == "build outside click", "unexpected replay failure")
    else:
        raise ValueError("expected display clock violation")
    timing = prior["memory"]["clicks"]["timing"](dict(rejected, arm="gpui"))
    gap = timing["first"] - timing["dispatch"]
    require(gap < 0 and rejected["post"] + timing["first"] < rejected["receipts"][0][5],
            "expected green before receipt and send")
    return original, gap


def groups():
    hashes = verify()
    pilot, a, b, repeat = map(records, FILES)
    validate(pilot, [-1], hashes)
    original, _ = rejected_block(hashes)
    require(a[len(CELLS):2 * len(CELLS)] == original, "original order")
    # Validate the original records before replacing all six launches in block 1.
    validate(a + b, range(6), hashes, original=True)
    selected = [r for r in a if r["block"] != 1] + b + repeat
    data = validate(selected, [0, 2, 3, 4, 5, 1], hashes)
    yield from data.items()
    pairs = [(h + "-later", h + "-now") for h in HOSTS]
    pairs += [(h + "-now", h + "-control") for h in HOSTS]
    pairs += [("rune-" + v, "gpui-" + v) for v in CONDITIONS]
    for left, right in pairs:
        yield left + "-minus-" + right, {
            i: {key: value - data[right][i][key] for key, value in item.items()
                if key in data[right][i]} for i, item in data[left].items()
        }


def campaign(*, without_repeat=False):
    for condition, samples in groups():
        for metric in samples[0]:
            values = [sample[metric] for i, sample in samples.items() if not (without_repeat and i == 1)]
            yield [condition, metric, len(values), min(values), median(values), max(values),
                   sum(v < 0 for v in values)]


def trials():
    data = dict(groups())
    keys = list(data["rune-now"][0])
    yield ["block", "condition", *keys]
    for i in data["rune-now"]:
        for label in order(i):
            yield [i, label, *(data[label][i].get(k) for k in keys)]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    choices = parser.add_mutually_exclusive_group()
    choices.add_argument("--trials", action="store_true")
    choices.add_argument("--without-repeat", action="store_true")
    args = parser.parse_args()
    writer = csv.writer(sys.stdout, lineterminator="\n")
    if args.trials:
        writer.writerows(trials())
    else:
        writer.writerow(["condition", "metric", "n", "min", "median", "max", "negative"])
        writer.writerows(campaign(without_repeat=args.without_repeat))
