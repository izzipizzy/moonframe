"""Trace AppKit dequeue, delivery, run loop, display link and first change. Units are µs."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/input-route"
frame = runpy.run_path(str(HERE.parent / "frame-delivery/report.py"))
require, manifest = frame["require"], frame["manifest"]
order = runpy.run_path(str(HERE / "match.py"))["order"]
variants = runpy.run_path(str(HERE / "variants.py"))["variants"]
PILOTS = ("pilot", "retry", "typed", "rename", "loop", "match")
BATCHES = (*PILOTS, "paired")
PAIRS = (("rune-trace", "gpui-trace"), ("rune-control", "gpui-control"),
         ("rune-trace", "rune-control"), ("gpui-trace", "gpui-control"),
         ("rune-skip", "rune-trace"), ("rune-fallback", "rune-trace"))


def read(name):
    return [json.loads(line) for line in (RAW / (name + ".jsonl")).read_text().splitlines()]


def verify():
    guest = manifest(RAW / "guest.sha256")
    prior = manifest(RAW.parent / "frame-delivery/guest.sha256")
    for name, digest in prior.items():
        if not name.endswith(".jsonl"):
            require(guest[name] == digest, name)
    for name, text in variants().items():
        require(hashlib.sha256(text.encode()).hexdigest() == guest[name], name)
    for path in (HERE / "match.py", HERE / "Match.m", HERE / "Route.m",
                 *(RAW / (name + ".jsonl") for name in BATCHES)):
        require(hashlib.sha256(path.read_bytes()).hexdigest() == guest[path.name], path.name)
    host = manifest(RAW / "host.sha256")
    for name in ("../../frame-delivery/load.py", *(b + "-load.jsonl" for b in BATCHES)):
        require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == host[name], name)
    return guest


def one(events, kind):
    matches = [e for e in events if e[0] == kind]
    require(len(matches) == 1, "expected one " + kind)
    return matches[0]


def submit_age(row):
    """Wall stamps at app up entry and the preceding Rune submission in this launch."""
    wall = row["receipts"][1][6]
    last = max(t for t, s, o in row["marks"] if (s, o) == ("submitted", "rune") and t < wall)
    return wall - last


def previous():
    """Independent historical comparison. No pooling with the intervention."""
    yield ["study", "block", "pid", "stripe", "prev_submit_age", "up_return_to_dispatch"]
    for study, name in (("frame-submit", "paired.jsonl"), ("frame-delivery", "quiet.jsonl")):
        root = RAW.parent / study
        digest = manifest(root / "guest.sha256")
        data = (root / name).read_bytes()
        require(hashlib.sha256(data).hexdigest() == digest[name], study)
        for row in map(json.loads, data.splitlines()):
            if row["arm"] == "rune-parallel" and row["hook"]:
                require(row["sha256"] == digest["rune-parallel"], "prior host")
                yield [study, row["block"], row["pid"], row.get("stripe"), submit_age(row),
                       frame["intervals"](row)["up_return_to_dispatch"]]


def intervals(row, batch):
    # Post-collection regression checks on the complete recordings. No row selection.
    m = frame["intervals"](row)
    detail = {}
    p, mode, events = row["post"], row["mode"], row["route"]
    sent = p + m["dispatch"]
    down, up, _, window_up = row["receipts"]
    rune = row["arm"] == "rune-parallel"
    if rune:
        require(sent > up[8], "Rune send before up return")
        m["prev_submit_age"] = submit_age(row)
    else:
        require(window_up[5] <= sent <= window_up[8], "GPUI send outside window up")
    if mode == "control":
        require(not events, "unexpected control events")
        return m, detail
    for kind, receipt in (("down", down), ("up", up)):
        _, end, begin, event = one(events, kind)
        require(event == receipt[4] and begin <= end <= receipt[5] and end >= p, "dequeue " + kind)
        m["dequeue_" + kind] = end - p
        m[kind + "_to_app"] = receipt[5] - end
        if kind == "up":
            require(begin >= down[8], "up poll during down")
            m.update(down_return_to_poll=begin - down[8], up_poll=end - begin)
    kinds = {e[0] for e in events}
    if batch == "loop":
        _, begin, end, flag = one(events, "gate")
        require(bool(flag) == (mode == "hold") and up[8] <= begin <= end, "gate")
        require(end - begin >= (20000 if flag else 0), "short gate")
        require((sent >= end) if rune else (sent < begin), "gate order")
        detail.update(gate=begin - p, held=end - begin)
        return m, detail
    if batch not in ("match", "paired") or not rune:
        require(kinds <= {"down", "up", "other"}, "unexpected pilot hooks")
        return m, detail
    require(one(events, "observer")[2] == 160, "observer mask")
    for key, begin, end, arg in events:
        if key in ("clear", "tick", "start", "withheld", "wake"):
            require(begin <= end, "negative span")
        if key in ("tick", "start"):
            require(arg == 0, "display link error")
    for kind, receipt in (("down", down), ("up", up)):
        wakes = sorted(t for k, t, a, b in events if k == "wake" and b == 1
                       and receipt[5] <= t <= a <= receipt[8])
        require(len(wakes) == 2, "missing main wake pair")
        m[kind + "_last_wake"] = wakes[-1] - p
    clears = sorted((t, a) for k, t, a, b in events if k == "clear" and b == 32 and t >= up[8])
    enclosing = [(t, a) for t, a in clears if t <= sent <= a]
    require(clears and len(enclosing) <= 1, "clear coverage")
    detail.update(first_clear=clears[0][0] - p,
                  clear_count_before_send=sum(a < sent for _, a in clears))
    if enclosing:
        detail.update(send_clear=enclosing[0][0] - p, clear_return=enclosing[0][1] - p)
    if mode == "fallback":
        require("fallback" in kinds and not kinds & {"registered", "tick", "withheld", "start"},
                "fallback still paced")
        return m, detail
    one(events, "registered")
    require("fallback" not in kinds, "unexpected fallback")
    ticks = sorted(t for k, t, a, b in events if k == "tick" and t >= up[8])
    require(ticks, "missing tick")
    m["up_return_to_tick"] = ticks[0] - up[8]
    m["tick_to_dispatch"] = sent - ticks[0]
    detail["tick"] = ticks[0] - p
    if mode == "skip":
        _, withheld, _, _ = one(events, "withheld")
        require(window_up[5] <= withheld < ticks[0], "skip order")
        detail["withheld"] = withheld - p
        m["withheld_to_dispatch"] = sent - withheld
    else:
        require("withheld" not in kinds, "unexpected skip")
    return m, detail


def validate(rows, batch, hashes):
    expected = [(b, label) for b in (range(6) if batch == "paired" else [-1]) for label in order(b)]
    if batch == "loop":
        expected[-2:] = [(-1, "rune-hold"), (-1, "gpui-hold")]
    require(len(rows) == len(expected), "incomplete batch")
    previous = 0
    for row, (block, label) in zip(rows, expected):
        renderer, mode = label.split("-")
        host = renderer + "-parallel"
        require(row["host"] == row["arm"] == host and row["sha256"] == hashes[host], "binary")
        require(row["block"] == block and row["hook"] is True and row["delay_ms"] == 0
                and row["mode"] == mode, "condition")
        require("failure" not in row and previous < row["start"][0], "overlap or failure")
        previous = row["end"][2]
        m, extra = intervals(row, batch)
        yield dict(batch=batch, block=block, condition=label, pid=row["pid"]), m, extra


def trials():
    hashes = verify()
    pids = set()
    for name in BATCHES:
        frame["load_window"](read(name + "-load"))
        for meta, metrics, detail in validate(read(name), name, hashes):
            require(meta["pid"] not in pids, "PID reuse")
            pids.add(meta["pid"])
            yield meta, metrics, detail


def groups():
    data = {}
    for meta, metrics, _ in trials():
        if meta["batch"] == "paired":
            data.setdefault(meta["condition"], {})[meta["block"]] = metrics
    yield from data.items()
    for left, right in PAIRS:
        yield left + "-minus-" + right, {
            b: {k: v - data[right][b][k] for k, v in m.items() if k in data[right][b]}
            for b, m in data[left].items()}


def campaign():
    for label, blocks in groups():
        for key in blocks[0]:
            values = [m[key] for m in blocks.values()]
            yield [label, key, len(values), min(values), median(values), max(values),
                   sum(v < 0 for v in values)]


def routes():
    rows = [dict(meta, **m, **extra) for meta, m, extra in trials()]
    fields = list(dict.fromkeys(k for row in rows for k in row))
    yield fields
    for row in rows:
        yield [row.get(k) for k in fields]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--prior", action="store_true")
    mode.add_argument("--routes", action="store_true")
    mode.add_argument("--load", action="store_true")
    args = parser.parse_args()
    writer = csv.writer(sys.stdout, lineterminator="\n")
    if args.load:
        verify()
        print(json.dumps({b: frame["load_window"](read(b + "-load")) for b in BATCHES}, indent=2))
    elif args.prior:
        writer.writerows(previous())
    elif args.routes:
        writer.writerows(routes())
    else:
        writer.writerow(["condition", "metric", "n", "min", "median", "max", "negative"])
        writer.writerows(campaign())
