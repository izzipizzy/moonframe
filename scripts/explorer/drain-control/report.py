"""Replay controlled Rune service, event identity and cross-target motion. Times in µs."""
from collections import defaultdict
import hashlib
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/drain-control"
driver = runpy.run_path(str(HERE / "run.py"))
stream = runpy.run_path(str(HERE.parent / "drain-stream/report.py"))
require, records, manifest = stream["require"], stream["records"], stream["manifest"]
csv_text = stream["csv_text"]


def movement(row, labels):
    observed = defaultdict(list)
    for layer, tag, start, end in row["motion"]:
        require(layer in (0, 1) and 101 <= tag <= 160 and start <= end, "move receipt")
        observed[layer,tag].append((start,end))
    trace = []
    require(len(row["moves"]) == 60, "move count")
    previous = 0
    last_app = 0
    for i, (tag, x, begin, returned) in enumerate(row["moves"]):
        after, step = divmod(i, 4)
        a, b = row["posts"][after:after+2]
        require(tag == 101+i and x == a[1] + (b[1]-a[1])*(step+1)//4, "move path")
        require(max(a[4], previous) <= begin <= returned <= b[2], "move posting order")
        previous = returned
        app, window = observed[0,tag], observed[1,tag]
        require(all(t >= begin for t,_ in app+window), "move before post")
        if app and window:
            require(app[0][0] <= window[0][0] <= window[0][1] <= app[0][1], "move nesting")
        next_down = row["receipts"][4*(after+1)][5]
        prior_up = row["receipts"][4*after+1][8]
        backwards = bool(app and app[0][0] < last_app)
        outside = bool(app and not prior_up <= app[0][0] <= next_down)
        trace.append(dict(**labels, tag=tag, source=a[0], target=b[0], step=step+1, x=x,
                          app=len(app), window=len(window), backwards=int(backwards),
                          outside=int(outside), post_app_us=app[0][0]-begin if app else None))
        if app:
            last_app = app[0][0]
    return trace

def analyze(row):
    # One rejected non-press guard lacks a preceding pace stamp. Preserve the
    # raw record, check its exact context and never invent an admission code.
    if (row["block"], row["arm"], row["service_ms"]) == (3, "rune-candidate-parallel", 8):
        drain = row["drain"]
        unpaired = [1797492604227146, "guard", 66048]
        require(drain.count(unpaired) == 1, "unpaired guard")
        i = drain.index(unpaired)
        require(drain[i-1][1:] == ["pace", 11] and drain[i+1][1:] == ["pace", 1],
                "changed unpaired guard context")
        a,wall,b = row["request"]
        t = unpaired[0] - wall + (a+b)/2
        require(row["receipts"][29][8] < t < row["receipts"][33][5], "guard outside burst gap")
        row = dict(row, drain=drain[:i]+drain[i+1:])
    trial, events = stream["analyze"](row)
    # Classify at the first opportunity following each application up return.
    if trial["arm"] == "candidate":
        a, wall, b = row["request"]
        offset = wall - (a+b)/2
        for up, event in zip(row["receipts"][1::4], events):
            if event["decision"] == 10:
                after = [(k,v) for t,k,v in row["drain"] if t-offset >= up[8] and k in ("pace","guard")]
                require(after[:2] == [("pace",10), ("guard",65536 if event["early"] else 131072)],
                        "unexpected queued action count")
    labels = dict(block=trial["block"], arm=trial["arm"], service_ms=row["service_ms"])
    moves = movement(row, labels)
    previous = 0
    for i, (e, job) in enumerate(zip(events, row["worker"][1:])):
        service = row["service_ms"]*1000
        require(job["deadline"] == job["start"]+service <= job["finish"], "service deadline")
        send = job["start"] - e["up_start_us"] + e["up_send_us"]
        queue = max(0, previous-send)
        handoff = job["start"] - max(send, previous)
        require(handoff >= 0 and e["up_finish_us"] ==
                e["up_send_us"]+queue+handoff+e["compute_us"], "service accounting")
        previous = job["published"]
        interval = None if i in (0,8) else row["posts"][i][2]-row["posts"][i-1][2]
        e.update(service_ms=row["service_ms"], queue_us=queue, handoff_us=handoff,
                 service_us=e.pop("compute_us"), overshoot_us=job["finish"]-job["deadline"],
                 cpu_us=job["cpu_ns"]/1000, interval_us=interval)
    trial.update(service_ms=row["service_ms"], app_moves=sum(m["app"] for m in moves),
                 window_moves=sum(m["window"] for m in moves),
                 missing_moves=sum(m["app"] == 0 for m in moves),
                 duplicate_moves=sum(max(m["app"]-1,0) for m in moves),
                 reordered_moves=sum(m["backwards"] for m in moves),
                 late_moves=sum(m["outside"] for m in moves))
    for field in ("interval_us", "queue_us", "handoff_us", "service_us", "overshoot_us", "up_start_us"):
        trial[field] = median(e[field] for e in events if e[field] is not None)
    anchors = [row[k] for k in ("start", "callback", "request", "capture_end", "idle", "end")]
    require(all(a <= b for a,_,b in anchors), "clock bracket")
    offsets = [wall-(a+b)/2 for a,wall,b in anchors]
    a, wall, b = row["worker"][0]["anchor"]
    trial.update(drift_us=max(offsets)-min(offsets), worker_error_us=abs(wall-(a+b)/2-offsets[2]))
    return trial, events, moves


def verify():
    hashes = manifest(RAW / "guest.sha256")
    pinned = manifest(RAW.parent / "drain-stream/guest.sha256")
    initial = manifest(RAW / "pilot.sha256")
    for name in ("rune-base-parallel", "rune-candidate-parallel", "app/main.luau", "Observe.m",
                 "guest.sh", "app/providers/searcher/provider.toml"):
        require(hashes[name] == pinned[name], name)
    for name in ("gesture.swift", "gesture"):
        original = "initial.swift" if name.endswith(".swift") else "initial-gesture"
        require(initial[name] == hashes[original] != hashes[name], "pilot observer revision")
    require(initial["pilot.jsonl"] == hashes["pilot.jsonl"] and initial["stamps.swift"] == hashes["stamps.swift"],
            "pilot correspondence")
    require(hashlib.sha256((HERE / "run.py").read_bytes()).hexdigest() == hashes["stream.py"], "run.py")
    for name, digest in manifest(RAW / "host.sha256").items():
        require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == digest, name)
    for name in ("pilot.jsonl", "pilot2.jsonl", "main.jsonl", "guest.txt", "toolbox.sha256", "pilot.sha256"):
        require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == hashes[name], name)
    return hashes


def replay():
    hashes = verify()
    windows, clicks, moves = [], [], []
    previous = 0
    for batch, blocks in (("pilot", [-1]), ("pilot2", [-1]), ("main", range(6))):
        stream["submit"]["frame"]["load_window"](records(RAW / (batch + "-load.jsonl")))
        data = records(RAW / (batch + ".jsonl"))
        order = [(b, arm, service) for b in blocks for arm, service in driver["order"](b)]
        if batch == "pilot":
            order = order[:2]
        require(len(data) == len(order), "launch count")
        for row, (block, arm, service) in zip(data, order):
            require(previous < row["start"][0] and row["block"] == block and row["service_ms"] == service,
                    "schedule")
            require(row["host"] == row["arm"] == f"rune-{arm}-parallel" and row["sha256"] == hashes[row["host"]],
                    "binary order")
            require(row["delay_ms"] == 250 and row["dwell"] == 12000 and row["mode"] == "trace"
                    and row["exit"][:2] == [row["pid"], -15], "run parameters")
            if batch == "pilot" and arm == "candidate":
                require(row.get("failure") == "('trace ', '', 5)" and not row["receipts"]
                        and len(row["worker"]) == 1, "lost failed attempt")
                previous = row["request"][2]
                continue
            require("failure" not in row and (batch == "pilot" or row["marker"][2] >= 148), "marker")
            previous = row["end"][2]
            result, events, path = analyze(row)
            if batch == "main":
                windows.append(result)
                clicks.extend(events)
                moves.extend(path)
    return windows, clicks, moves


def trials():
    return replay()[0]


def events():
    return replay()[1]


def gestures():
    return replay()[2]

def groups():
    rows, events, _ = replay()
    groups = {}
    for arm in driver["ARMS"]:
        for service in driver["SERVICES"]:
            def included(r):
                return r["arm"] == arm and r["service_ms"] == service
            trials = list(filter(included, rows))
            clicks = list(filter(included, events))
            counts = ("posts", "actions", "missed", "duplicates", "ordered", "early", "restart_waits",
                      "waits", "busy", "commits", "ticks", "under_period", "tight_gaps", "idle_us",
                      "idle_ticks", "idle_commits", "idle_polls", "green", "app_moves", "window_moves",
                      "missing_moves", "duplicate_moves", "reordered_moves", "late_moves")
            stats = {k: sum(r[k] for r in trials) for k in counts}
            for key in ("up_send_us", "up_start_us", "up_finish_us", "queue_us", "handoff_us", "interval_us",
                        "service_us", "overshoot_us", "cpu_us", "post_send_us"):
                stats[key] = median(r[key] for r in clicks if r[key] is not None)
            for key in ("up_send_us", "up_finish_us", "overshoot_us"):
                stats["p95_"+key] = stream["percentile"]([r[key] for r in clicks])
                stats["max_"+key] = max(r[key] for r in clicks)
            for key in ("last_tick_us", "last_commit_us", "green_us", "median_gap_us"):
                sample = [r[key] for r in trials if r[key] is not None]
                stats[key] = median(sample) if sample else None
            stats.update(n=len(trials), min_gap_us=min(r["min_gap_us"] for r in trials),
                         backlog=max(r["backlog"] for r in trials),
                         queued=sum(r["queue_us"] > 0 for r in clicks))
            groups[f"{arm}-{service}"] = stats
    return groups


def compare(matched, keys):
    result = dict(n=len(matched))
    for key in keys:
        delta = [b[key]-a[key] for a,b in matched if a[key] is not None and b[key] is not None]
        result[key] = median(delta) if delta else None
        result[key+"_lower"] = sum(d < 0 for d in delta)
    return result


def pairs():
    trials, events, _ = replay()
    windows = {(r["service_ms"],r["block"],r["arm"]):r for r in trials}
    positions = {(r["service_ms"],r["block"],r["lane"],r["arm"]):r for r in events}
    data = {}
    common = ("up_send_us", "queue_us", "handoff_us", "up_start_us", "up_finish_us", "service_us")
    for s in driver["SERVICES"]:
        blocks = [(windows[s,b,"base"], windows[s,b,"candidate"]) for b in range(6)]
        clicks = [(positions[s,b,l,"base"], positions[s,b,l,"candidate"])
                  for b in range(6) for l in stream["driver"]["LANES"]]
        groups = dict(windows=compare(blocks, common + ("green_us","last_commit_us","min_gap_us","commits")))
        for name, items in (
            ("all", clicks),
            ("openers", [(a,b) for a,b in clicks if a["seq"] in (1,9)]),
            ("later", [(a,b) for a,b in clicks if a["seq"] not in (1,9)]),
            ("both_wait", [(a,b) for a,b in clicks if a["decision"] == b["decision"] == 10]),
            ("running_wait", [(a,b) for a,b in clicks if a["decision"] == b["decision"] == 0]),
        ):
            groups[name] = compare(items, common + ("post_send_us",))
        data[s] = groups
    return data


if __name__ == "__main__":
    table = {"--csv": trials, "--events": events, "--gestures": gestures}
    if len(sys.argv) == 2 and sys.argv[1] in table:
        sys.stdout.write(csv_text(table[sys.argv[1]]()))
    else:
        print(json.dumps(dict(groups=groups(), pairs=pairs()), indent=2))
