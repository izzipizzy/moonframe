"""Replay instrumented first clicks. Durations are microseconds, including signed deltas."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/input-pacing"
driver = runpy.run_path(str(HERE / "pacing.py"))
bounds = runpy.run_path(str(HERE / "boundaries.py"))
route = bounds["route"]
frame, require, manifest = route["frame"], route["require"], route["manifest"]
order, delays = driver["order"], driver["DELAYS"]
BATCHES = ("pilot", "paired")
PAIRS = [(left + "-" + when, right + "-" + when)
         for when in delays for left, right in (("rune-skip", "rune-trace"),
                                              ("rune-once", "rune-trace"),
                                              ("rune-trace", "gpui-trace"))]
PAIRS += [(arm + "-early", arm + "-idle") for arm in driver["ARMS"]]


def read(name):
    return [json.loads(x) for x in (RAW / (name + ".jsonl")).read_text().splitlines()]


def verify():
    guest = manifest(RAW / "guest.sha256")
    prior = manifest(RAW.parent / "input-route/guest.sha256")
    for name in ("gpui-parallel", "rune-parallel", "app/main.luau", "run.py", "run_native.py",
                 "measure.py", "first.swift", "trace.swift", "dispatch.py", "Receipt.m",
                 "delivery.py", "Receipt.dylib", "frames.py", "trial.py", "observe.swift",
                 "stamps.swift", "pixel", "Match.m", "match.py", "routed.py"):
        require(guest[name] == prior[name], name)
    for path in (HERE / "pacing.py", HERE.parent / "input-route/Match.m",
                 HERE.parent / "input-route/match.py", *(RAW / (b + ".jsonl") for b in BATCHES)):
        require(hashlib.sha256(path.read_bytes()).hexdigest() == guest[path.name], path.name)
    source = driver["probe"]((HERE.parent / "input-route/Match.m").read_text())
    require(hashlib.sha256(source.encode()).hexdigest() == guest["Pacing.m"], "probe")
    host = manifest(RAW / "host.sha256")
    for name in ("../../frame-delivery/load.py", *(b + "-load.jsonl" for b in BATCHES)):
        require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == host[name], name)
    return guest


def intervals(row):
    m, detail = bounds["boundaries"](row)
    p, events = row["post"], row["route"]
    sent = p + m["dispatch"]
    renderer = row["arm"].split("-")[0]
    marks = row["marks"]
    send = next(t for t, stage, scope in marks if (stage, scope) == ("send", "shell"))
    built = next(t for t, stage, scope in marks
                 if (stage, scope) == ("built", renderer) and t >= send + m["shell_settle"])
    m["dispatch_to_built"] = built - send
    m["up_return_to_callback"] = m["up_return_to_dispatch"] + m["dispatch_to_callback"]
    if renderer == "gpui":
        return m, detail
    up = row["receipts"][1]
    submitted = [t for t, stage, scope in marks if (stage, scope) == ("submitted", "rune")]
    output = next(t for t in submitted if t >= built)
    m["dispatch_to_submit"] = output - send
    m["submit"] = m["dispatch"] + m["dispatch_to_submit"]
    m["submit_to_callback"] = m["first_callback"] - m["submit"]
    periods = [(t, a, b) for kind, t, a, b in events if kind == "period"]
    require(sorted(t for t, _, _ in periods) ==
            sorted(t for k, t, _, _ in events if k in ("tick", "withheld")), "tick coverage")
    require(all(min(a, b) > 0 for _, a, b in periods), "unknown refresh period")
    period = median(1e6 * a / b for _, a, b in periods)
    detail["period_us"] = round(period, 3)
    detail["age_band"] = "recent" if m["prev_submit_age"] < 1.5 * period else "older"
    # Independent calibration with the 0–1 µs bracket inside application up.
    app_offset = up[6] - (up[5] + up[7]) / 2
    detail["up_anchor_dispatch"] = send - app_offset - p
    detail["up_anchor_tick_to_dispatch"] = detail["up_anchor_dispatch"] - detail["tick"]
    transitions = sorted((t, k, a) for k, t, a, b in events if k in ("start", "stop") and not b)
    before = [(t, k, a) for t, k, a in transitions if a <= up[5]]
    if before:
        t, state, end = before[-1]
        detail.update(last_link_event=state, link_age=up[5] - end)
    detail["tick_before_dispatch"] = int(sent > p + detail["tick"])
    require((detail["up_anchor_tick_to_dispatch"] > 0) == bool(detail["tick_before_dispatch"]),
            "ambiguous tick order")
    armed = [e for e in events if e[0] == "armed"]
    declined = [e for e in events if e[0] == "declined"]
    if row["mode"] == "once":
        _, opened, limit, _ = route["one"](armed, "armed")
        require(up[5] <= opened <= up[8] and limit == 60000, "arm")
        require(len(declined) <= 1, "duplicate intervention")
        if declined:
            _, t, end, error = declined[0]
            require(opened <= t < opened + limit and t <= end and error < 0, "decline")
            detail["declined"] = t - p
            later = [a for a, k, b in transitions if k == "start" and a >= end]
            if later:
                detail["restarted"] = later[0] - p
    else:
        require(not armed and not declined, "unplanned intervention")
    return m, detail


def validate(rows, blocks, hashes):
    expected = [(b, label) for b in blocks for label in order(b)]
    require(len(rows) == len(expected), "incomplete batch")
    previous = 0
    for row, (block, label) in zip(rows, expected):
        renderer, mode, when = label.split("-")
        host = renderer + "-parallel"
        require(row["host"] == row["arm"] == host and row["sha256"] == hashes[host], "binary")
        require(row["block"] == block and row["hook"] is True and row["delay_ms"] == delays[when]
                and row["mode"] == mode, "condition")
        require("failure" not in row and previous < row["start"][0], "overlap or failure")
        previous = row["end"][2]
        metrics, detail = intervals(row)
        yield dict(block=block, condition=label, pid=row["pid"]), metrics, detail


def trials():
    hashes = verify()
    pids = set()
    for batch in BATCHES:
        frame["load_window"](read(batch + "-load"))
        for meta, metrics, detail in validate(read(batch), [-1] if batch == "pilot" else range(8), hashes):
            require(meta["pid"] not in pids, "PID reuse")
            pids.add(meta["pid"])
            yield meta, metrics, detail


def groups():
    data = {}
    for meta, metrics, _ in trials():
        if meta["block"] != -1:
            data.setdefault(meta["condition"], {})[meta["block"]] = metrics
    yield from data.items()
    for left, right in PAIRS:
        yield left + "-minus-" + right, {
            b: {k: v - data[right][b][k] for k, v in m.items() if k in data[right][b]}
            for b, m in data[left].items()}


def campaign():
    for label, blocks in groups():
        for key in dict.fromkeys(k for m in blocks.values() for k in m):
            values = [m[key] for m in blocks.values() if key in m]
            yield [label, key, len(values), min(values), median(values), max(values),
                   sum(v < 0 for v in values)]


def routes():
    rows = [dict(meta, **m, **extra) for meta, m, extra in trials()]
    fields = list(dict.fromkeys(k for row in rows for k in row))
    yield fields
    for row in rows:
        yield [row.get(k) for k in fields]


def age():
    """Observed state at up. Never mix probe modes or include the pilots."""
    yield ["mode", "prior_age", "last_link_event", "n", "ticks_before_send", "declines",
           "min_up_to_send", "median_up_to_send", "max_up_to_send", "median_send_to_submit",
           "median_up_to_callback"]
    cells = {}
    for meta, m, extra in trials():
        if meta["block"] == -1 or "prev_submit_age" not in m:
            continue
        key = (meta["condition"].split("-")[1], extra["age_band"], extra.get("last_link_event", "unknown"))
        cells.setdefault(key, []).append((m, extra))
    for key, rows in sorted(cells.items()):
        waits = [m["up_return_to_dispatch"] for m, _ in rows]
        yield [*key, len(rows), sum(x["tick_before_dispatch"] for _, x in rows),
               sum("declined" in x for _, x in rows), min(waits), median(waits), max(waits),
               median(m["dispatch_to_submit"] for m, _ in rows),
               median(m["up_return_to_callback"] for m, _ in rows)]


def halves():
    yield ["condition", "block_range", "n", "post_to_down", "up_return_to_dispatch",
           "dispatch", "first_callback", "first"]
    for label, blocks in groups():
        for start in (0, 4):
            rows = [blocks[b] for b in range(start, start + 4)]
            yield [label, f"{start}..{start + 3}", len(rows),
                   *(median(m[k] for m in rows) for k in
                     ("post_to_down", "up_return_to_dispatch", "dispatch", "first_callback", "first"))]


def load_stats():
    verify()
    stats = {b: frame["load_window"](read(b + "-load")) for b in BATCHES}
    counters, clicks = read("paired-load"), read("paired")
    # Coarse host context only. Do not use these epoch boundaries to time input.
    for first, last in [(0, 3), (4, 7), *((b, b) for b in range(8))]:
        start = next(r["start"][1] for r in clicks if r["block"] == first)
        end = next(r["end"][1] for r in reversed(clicks) if r["block"] == last)
        stats[f"{first}..{last}"] = frame["load_window"](
            [c for c in counters if start <= c["epoch_us"] <= end])
    return stats


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--routes", action="store_true")
    mode.add_argument("--age", action="store_true")
    mode.add_argument("--halves", action="store_true")
    mode.add_argument("--load", action="store_true")
    args = parser.parse_args()
    writer = csv.writer(sys.stdout, lineterminator="\n")
    if args.load:
        print(json.dumps(load_stats(), indent=2))
    elif args.age:
        writer.writerows(age())
    elif args.halves:
        writer.writerows(halves())
    elif args.routes:
        writer.writerows(routes())
    else:
        writer.writerow(["condition", "metric", "n", "min", "median", "max", "negative"])
        writer.writerows(campaign())
