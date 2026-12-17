"""Verify the original posting schedule before attributing serial worker delays."""
import hashlib
import json
from pathlib import Path
import runpy
from statistics import mean, median
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/drain-arrival"
driver = runpy.run_path(str(HERE / "run.py"))
control = runpy.run_path(str(HERE.parent / "drain-control/report.py"))
stream = control["stream"]
require, records, manifest = stream["require"], stream["records"], stream["manifest"]
csv_text = stream["csv_text"]
DURATIONS = ("post_drift_us", "post_up_us", "post_send_us", "up_send_us", "queue_us", "handoff_us",
             "up_start_us", "service_us", "overshoot_us", "up_finish_us", "post_finish_us",
             "post_publish_us", "intended_finish_us", "intended_publish_us", "interval_us")


# Exact trace gaps in the archived candidate. Never infer a missing timestamp or mask.
GAPS = {(-1, 8, 15): "guard", (1, 65, 10): "press", (2, 65, 16): "pace",
        (3, 8, 15): "guard", (4, 65, 12): "pace"}


def dispatch(row):
    times, offset, error = stream["native"](row)
    jobs, lanes = stream["work"](row, offset)
    arm = row["arm"].split("-")[1]
    labels = dict(block=row["block"], arm=arm)
    sends = [t-offset for t,k,s in row["marks"] if k == "send" and s == "shell"]
    settled = [t-offset for t,k,s in row["marks"] if k == "settled" and s == "shell"]
    require(len(sends) == len(settled) == len(jobs) == len(times), "dispatch count")
    require(lanes == driver["LANES"], "gesture sequence")
    drain = [(t-offset,k,v) for t,k,v in row["drain"]]
    events = []
    for i, (lane, send, end, job) in enumerate(zip(lanes, sends, settled, jobs)):
        post, up, dwell = times[lane]
        limit = times[lanes[i+1]][1] if i+1 < len(lanes) else row["end"][0]
        require(up <= send <= end < limit and send <= job["received"], "shell interval")
        before = [(t,k,v) for t,k,v in drain if up <= t <= send]
        press = [t for t,k,_ in before if k == "press"]
        guards = [(t,v) for t,k,v in before if k == "guard"]
        pace = [(t,v) for t,k,v in before if k == "pace"]
        early = [t for t,k,_ in drain if end <= t < limit and k == "early"]
        gap = GAPS.get((row["block"],row["service_ms"],i+1), "") if arm == "candidate" else ""
        require(len(early) <= 1 and len(press) == int(gap != "press"), "press coverage")
        require(bool(pace) == (gap != "pace") and (not gap or early), "pace coverage")
        decision = pace[0][1] if pace else None
        if early:
            require(arm == "candidate" and len(guards) == int(gap != "guard") and
                    all(v == 65536 for t,v in guards) and (not pace or decision == 10),
                    "invalid early action")
            expected = [k for k in ("pace", "guard", "press") if k != gap]
            require([k for t,k,v in before] == expected and
                    not any(end < t < early[0] for t,k,v in drain), "early order")
        else:
            require(not guards and (arm == "base" or decision != 10), "unexpected guard")
        size, flags = divmod(guards[0][1], 65536) if guards else (None, None)
        events.append(dict(**labels, seq=i+1, lane=lane, expected_seq=driver["LANES"].index(lane)+1,
                           decision=decision, guard_size=size, flags=flags, gap=gap, early=int(bool(early)),
                           down_up_us=dwell, post_up_us=up-post, up_press_us=press[0]-up if press else None,
                           up_send_us=send-up, post_send_us=send-post, up_start_us=job["start"]-up,
                           up_finish_us=job["finish"]-up, compute_us=job["finish"]-job["start"],
                           busy=int(any(j["start"] <= send < j["finish"] for j in jobs[:i])),
                           outstanding=sum(j["published"] > send for j in jobs[:i])))
    require(sum(k=="early" for t,k,v in drain) == sum(e["early"] for e in events) and
            sum(k=="press" for t,k,v in drain) == sum(e["gap"]!="press" for e in events), "unmatched action")
    trial = dict(**labels, posts=len(times), actions=len(events), missed=len(times)-len(set(lanes)),
                 duplicates=len(lanes)-len(set(lanes)), ordered=int(lanes == driver["LANES"]),
                 restart_waits=sum(e["decision"] == 10 for e in events),
                 early=sum(e["early"] for e in events), gaps=sum(bool(e["gap"]) for e in events),
                 busy=sum(e["busy"] for e in events), backlog=max(e["outstanding"] for e in events),
                 error_us=error, **stream["pacing"](row, offset))
    return trial, events


def analyze(row):
    anchor = row["epoch"]
    require(row["request"][2] <= anchor < row["post"], "schedule anchor")
    require(row["due"] == [anchor + d for d in driver["OFFSETS"]], "absolute deadlines")
    require(not row["motion"], "unexpected tagged motion")
    trial, events = dispatch(row)
    require(len(events) == len(row["due"]) and trial["ordered"], "gesture sequence")
    guards = sum(kind == "guard" for _, kind, _ in row["drain"])
    service = row["service_ms"]
    previous = 0
    for i, (event, job) in enumerate(zip(events, row["worker"][1:])):
        lane, _, post, after_down, after_up = row["posts"][i]
        due = row["due"][i]
        up = row["receipts"][4*i+1][8]
        send = up + event["up_send_us"]
        require(lane == event["lane"] == driver["LANES"][i], "lane identity")
        require(post >= due, "early post")
        require(job["start"] + service*1000 == job["deadline"] <= job["finish"], "service deadline")
        queue = max(0, previous-send)
        handoff = job["start"] - max(send, previous)
        elapsed = event.pop("compute_us")
        require(handoff >= 0 and job["finish"] - due ==
                post-due + event["post_send_us"] + queue + handoff + elapsed, "service accounting")
        previous = job["published"]
        interval = None if i in (0, 8) else post-row["posts"][i-1][2]
        event.update(service_ms=service, intended_us=due, actual_us=post, post_drift_us=post-due,
                     interval_us=interval, after_down_us=after_down, after_up_us=after_up,
                     receipt_us=up, queue_us=queue, handoff_us=handoff,
                     service_us=elapsed, overshoot_us=job["finish"]-job["deadline"],
                     post_finish_us=job["finish"]-post, intended_finish_us=job["finish"]-due,
                     post_publish_us=job["published"]-post, intended_publish_us=job["published"]-due)
    trial.update(service_ms=service, guards=guards, two=sum(e["guard_size"] == 2 for e in events),
                 queued=sum(e["queue_us"] > 0 for e in events),
                 max_post_drift_us=max(e["post_drift_us"] for e in events),
                 final_publish_us=previous-row["due"][-1],
                 final_green_us=trial["green_us"] + row["posts"][-1][-1] - row["due"][-1]
                 if trial["green"] else None)
    for field in DURATIONS:
        trial[field] = median(e[field] for e in events if e[field] is not None)
    return trial, events


def verify():
    hashes = manifest(RAW / "guest.sha256")
    pinned = manifest(RAW.parent / "drain-control/guest.sha256")
    for name in ("rune-base-parallel", "rune-candidate-parallel", "app/main.luau", "Observe.m", "Receipt.m",
                 "guest.sh", "app/providers/searcher/provider.toml", "app/providers/searcher/worker.py"):
        require(hashes[name] == pinned[name], name)
    for name, path in (("stream.py", HERE / "run.py"), ("cursor.py", HERE / "cursor.py")):
        require(hashlib.sha256(path.read_bytes()).hexdigest() == hashes[name], name)
    for name, digest in manifest(RAW / "host.sha256").items():
        require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == digest, name)
    for name in ("guest.txt", "toolbox.sha256", *(batch+".jsonl" for batch in driver["BATCHES"])):
        require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == hashes[name], name)
    return hashes


def replay():
    hashes = verify()
    windows, clicks = [], []
    previous = 0
    for batch, blocks in driver["BATCHES"].items():
        stream["submit"]["frame"]["load_window"](records(RAW / (batch+"-load.jsonl")))
        rows = records(RAW / (batch+".jsonl"))
        order = [(block, arm, service) for block in blocks for arm, service in driver["order"](block)]
        require(len(rows) == len(order), "launch count")
        for row, (block, arm, service) in zip(rows, order):
            require(row["arm"] == row["host"] == f"rune-{arm}-parallel" and row["sha256"] == hashes[row["arm"]],
                    "binary identity")
            require(row["block"] == block and row["service_ms"] == service and previous < row["start"][0],
                    "schedule")
            require("failure" not in row and row["mode"] == "trace" and row["delay_ms"] == 250
                    and row["dwell"] == 12000 and row["exit"][:2] == [row["pid"], -15], "launch")
            previous = row["end"][2]
            trial, events = analyze(row)
            if block >= 0:
                windows.append(trial)
                clicks.extend(events)
    return windows, clicks


def trials():
    return replay()[0]


def events():
    return replay()[1]


def groups():
    windows, clicks = replay()
    result = {}
    for service in driver["SERVICES"]:
        for arm in driver["ARMS"]:
            def same(r):
                return r["arm"] == arm and r["service_ms"] == service
            rows = list(filter(same, windows))
            sample = list(filter(same, clicks))
            counts = ("posts", "actions", "ordered", "missed", "duplicates", "restart_waits", "guards", "two", "gaps",
                      "early", "queued", "busy", "green", "idle_ticks", "idle_commits", "idle_us", "idle_polls",
                      "commits", "ticks", "tight_gaps")
            stats = {key: sum(w[key] for w in rows) for key in counts}
            for field in DURATIONS:
                values = [e[field] for e in sample if e[field] is not None]
                stats[field] = median(values)
                stats["p95_"+field] = stream["percentile"](values)
                stats["max_"+field] = max(values)
            stats.update(n=len(rows), min_gap_us=min(w["min_gap_us"] for w in rows),
                         backlog=max(w["backlog"] for w in rows),
                         final_publish_us=median(w["final_publish_us"] for w in rows))
            greens = [w["final_green_us"] for w in rows if w["green"]]
            stats["final_green_us"] = median(greens) if greens else None
            result[f"{arm}-{service}"] = stats
    return result


def bursts():
    """Account from the first intended down through publication of the eighth reply."""
    clicks = events()
    result = []
    for i in range(0, len(clicks), 8):
        group = clicks[i:i+8]
        first, last = group[0], group[-1]
        require(first["seq"] in (1, 9) and first["queue_us"] == 0, "burst opening")
        send = first["post_drift_us"] + first["post_send_us"]
        waiting = sum(max(0, b["actual_us"] + b["post_send_us"] - a["actual_us"] - a["post_publish_us"])
                      for a,b in zip(group, group[1:]))
        handoffs = sum(e["handoff_us"] for e in group)
        target = 8 * first["service_ms"] * 1000
        overshoot = sum(e["overshoot_us"] for e in group)
        flush = sum(e["post_publish_us"]-e["post_finish_us"] for e in group)
        elapsed = last["actual_us"] + last["post_publish_us"] - first["intended_us"]
        require(send + waiting + handoffs + target + overshoot + flush == elapsed, "burst accounting")
        result.append(dict(block=first["block"], arm=first["arm"], service_ms=first["service_ms"],
                           burst=1 if first["seq"] == 1 else 2, queued=sum(e["queue_us"] > 0 for e in group),
                           early_first=first["early"], first_send_us=send, wait_for_send_us=waiting,
                           handoff_us=handoffs, target_us=target, overshoot_us=overshoot, flush_us=flush,
                           elapsed_us=elapsed, last_intended_publish_us=last["intended_publish_us"]))
    return result


def burst_pairs():
    rows = bursts()
    index = {(b["service_ms"], b["block"], b["burst"], b["arm"]): b for b in rows}
    result = {}
    for ms in driver["SERVICES"]:
        stats = {}
        for number in (None, 1, 2):
            matched = [(b, index[ms, b["block"], b["burst"], "candidate"]) for b in rows
                       if b["arm"] == "base" and b["service_ms"] == ms and
                       (number is None or number == b["burst"])]
            summary = dict(n=len(matched), early_first=sum(b["early_first"] for a,b in matched))
            for key in ("first_send_us", "wait_for_send_us", "handoff_us", "target_us",
                        "overshoot_us", "flush_us", "elapsed_us"):
                delta = [b[key] - a[key] for a,b in matched]
                summary[key] = mean(delta)
                summary[key+"_lower"] = sum(d < 0 for d in delta)
            stats[str(number or "all")] = summary
        result[ms] = stats
    return result


def pairs():
    windows, clicks = replay()
    index = {(w["service_ms"], w["block"], w["arm"]): w for w in windows}
    pos = {(e["service_ms"], e["block"], e["seq"], e["arm"]): e for e in clicks}
    blocks = sorted({w["block"] for w in windows})
    result = {}
    metrics = tuple(k for k in DURATIONS if k != "interval_us")
    for service in driver["SERVICES"]:
        paired = [(index[service,b,"base"], index[service,b,"candidate"]) for b in blocks]
        matched = [(pos[service,b,i,"base"], pos[service,b,i,"candidate"])
                   for b in blocks for i in range(1, 1+len(driver["LANES"]))]
        result[service] = dict(
            windows=control["compare"](paired, metrics+("final_publish_us","final_green_us")),
            all=control["compare"](matched, metrics),
            both_wait=control["compare"]([(a,b) for a,b in matched if a["decision"] == b["decision"] == 10],
                                         metrics))
    return result


if __name__ == "__main__":
    table = {"--csv": trials, "--events": events, "--bursts": bursts}
    if len(sys.argv) == 2 and sys.argv[1] in table:
        sys.stdout.write(csv_text(table[sys.argv[1]]()))
    else:
        print(json.dumps(dict(groups=groups(), pairs=pairs(), burst_means=burst_pairs()), indent=2))
