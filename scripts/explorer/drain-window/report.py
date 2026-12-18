"""Replay guest ordering and link the first changed sample to its tagged submission."""
import csv
import hashlib
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/drain-window"
driver = runpy.run_path(str(HERE / "probe.py"))
submit = runpy.run_path(str(HERE.parent / "frame-submit/report.py"))
timing = runpy.run_path(str(HERE.parent / "first-click/report.py"))["timing"]
require, manifest = submit["require"], submit["manifest"]
BATCHES = {"pilot": [-1], "main": range(6)}


def analyze(row):
    submit["frame"]["linked"](row)
    timing_row = timing(dict(row, arm="rune"))
    index, tag, item = submit["match"](row)
    events = submit["drawables"](row)
    require(tag > 1, "missing previous drawable")
    prev = events[tag - 1]["commit"][0]
    commit = item["commit"][0]
    callback = row["samples"][index][7]
    display = row["frames"][index][0]
    require(timing_row["first_count"] == 85 and display == row["post"] + timing_row["first"],
            "partial or mismatched first patch")
    require(len(row["receipts"]) == 4 and row["exit"][:2] == [row["pid"], -15], "receipt or exit")
    down, up, wd, wu = row["receipts"]
    for i, (pid, layer, button, count, _, begin, wall, end, returned) in enumerate(row["receipts"]):
        require(pid == row["pid"] and (layer, button) == divmod(i, 2) and count == 1, "event identity")
        require(row["post"] <= begin <= end <= returned, "receipt interval")
    for app, win in [(down, wd), (up, wu)]:
        require(app[4] == win[4] and app[5] <= win[5] <= win[8] <= app[8], "AppKit order")
    require(down[8] <= up[5], "delivery order")
    a, b, c = row["request"]
    offset = b - (a + c) / 2
    error = abs(offset - (up[6] - (up[5] + up[7]) / 2))
    origin = up[8]
    send = row["post"] + timing_row["dispatch"]
    require(origin <= send <= send + timing_row["settle"] <= commit <= callback, "send order")
    route = row["route"]
    for kind, _, _, status in route:
        require(kind not in ("fallback", "withheld", "armed", "declined"), "intervention")
        if kind in ("tick", "start", "stop"):
            require(status == 0, "display link error")
    periods = {a * 1e6 / b for kind, _, a, b in route if kind == "period"}
    require(len(periods) == 1, "refresh metadata")
    period = periods.pop()
    events_rust = [(t - offset, kind, value) for t, kind, value in row["drain"]]
    presses = [t for t, kind, _ in events_rust if kind == "press"]
    require(len(presses) == 1 and origin <= presses[0] <= send, "press count or timestamp")
    press = presses[0]
    pacing = [(t, v) for t, kind, v in events_rust if kind == "pace" and origin <= t <= commit]
    require(pacing and all(v in (0, 1, 2, 10, 11, 12) for t, v in pacing), "pace")
    wait = pacing[0][1] == 10
    admitted = next(t for t, code in pacing if code % 10)
    guards = [(t, v) for t, k, v in events_rust if k == "guard" and origin <= t < admitted]
    early = [t for t, k, _ in events_rust if k == "early" and origin <= t < admitted]
    candidate = row["arm"] == "rune-candidate-parallel"
    require(len(guards) == int(wait and candidate), "missing or spurious guard")
    flags = guards[0][1] % 65536 if guards else None
    queue = guards[0][1] // 65536 if guards else None
    require(len(early) == int(press < admitted), "unmarked early delivery")
    if early:
        require(wait and candidate and queue == 1 and not flags, "ineligible drain")
        require(pacing[0][0] <= guards[0][0] <= press <= send <= early[0] < admitted, "early order")
    require(admitted <= item["acquire"][0] <= commit, "acquired before opportunity")
    ticks = [t for k, t, _, _ in route if k == "tick" and t >= origin]
    return dict(block=row["block"], condition=row["condition"], pid=row["pid"],
                wait=int(wait), early=int(bool(early)), queue=queue, flags=flags,
                decision=pacing[0][1], up_pace_us=pacing[0][0]-origin,
                up_press_us=press-origin, up_send_us=send-origin, up_admit_us=admitted-origin,
                up_acquire_us=item["acquire"][0]-origin, up_commit_us=commit-origin,
                up_callback_us=callback-origin, up_display_us=display-origin,
                gap_us=commit-prev, period_us=round(period, 3), under_period=int(commit-prev < period),
                prior_age_us=origin-prev, down_commit=int(down[5] <= prev < up[5]),
                down_to_up_us=up[5]-down[5], up_tick_us=min(ticks)-origin if ticks else None,
                tag=tag, prior_sample=submit["decode"](row["tags"][index-1]),
                offset_error_us=error, drift_us=timing_row["drift"], bracket_us=timing_row["bracket"])

def records(path):
    return [json.loads(line) for line in path.read_text().splitlines()]


def verify():
    hashes = manifest(RAW / "guest.sha256")
    for name in ("probe.py", "guest.sh"):
        require(hashlib.sha256((HERE / name).read_bytes()).hexdigest() == hashes[name], name)
    for name, expected in manifest(RAW / "host.sha256").items():
        require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == expected, name)
    require(hashes["rune-base-parallel"] != hashes["rune-candidate-parallel"], "identical builds")
    return hashes


def trials():
    hashes = verify()
    out = []
    for name, blocks in BATCHES.items():
        path = RAW / (name + ".jsonl")
        require(hashlib.sha256(path.read_bytes()).hexdigest() == hashes[path.name], name)
        submit["frame"]["load_window"](records(RAW / (name + "-load.jsonl")))
        data = records(path)
        order = [(i, label) for i in blocks for label in driver["order"](i)]
        require(len(data) == len(order), "launch count")
        previous = 0
        for row, (number, label) in zip(data, order):
            arm, hold = label.split("-")
            require(row["arm"] == row["host"] == "rune-" + arm + "-parallel", "arm order")
            require(row["mode"] == "trace" and row["sha256"] == hashes[row["host"]], "binary")
            require(row["block"] == number and row["dwell"] == driver["HOLDS"][hold], "hold")
            require(row["delay_ms"] == 250 and "failure" not in row and previous < row["start"][0], "launch")
            previous = row["end"][2]
            trial = analyze(dict(row, condition=label))
            if number >= 0:
                out.append(trial)
    return out


def groups():
    data = trials()
    result = {}
    for key in driver["CELLS"]:
        subset = [r for r in data if r["condition"] == key]
        counts = dict(n=len(subset), waits=sum(r["wait"] for r in subset),
                      early=sum(r["early"] for r in subset),
                      under_period=sum(r["under_period"] for r in subset))
        for column in ("up_send_us", "up_commit_us", "gap_us", "up_callback_us"):
            counts[column] = median(row[column] for row in subset)
        result[key] = counts
    return result


if __name__ == "__main__":
    rows = trials()
    if sys.argv[1:] == ["--csv"]:
        writer = csv.DictWriter(sys.stdout, fieldnames=list(rows[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)
    else:
        print(json.dumps(groups(), sort_keys=True))

