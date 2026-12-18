"""Offline verification of repeated clicks and Rune opportunities in real guest windows."""
from collections import Counter
import csv
import hashlib
import io
import json
from math import ceil
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/drain-stream"
driver = runpy.run_path(str(HERE / "run.py"))
window = runpy.run_path(str(HERE.parent / "drain-window/report.py"))
require, manifest, records = window["require"], window["manifest"], window["records"]
submit = window["submit"]
TOPICS = ("render", "layout", "paint", "input", "search")
RANKS = {topic: sorted(range(i, 327680, 5), key=lambda n: -(37*n % 1009))[:10]
         for i, topic in enumerate(TOPICS)}


def native(row):
    posted = driver["LANES"]
    require(len(row["receipts"]) == len(posted)*4 and len(row["posts"]) == len(posted), "receipt count")
    require(row["marker"][1] == 640 and row["posts"][0][2] == row["post"], "marker")
    previous = row["request"][0]
    errors = []
    times = {}
    a, wall, b = row["request"]
    offset = wall - (a+b)/2
    for i, (lane, x, begin, down, up) in enumerate(row["posts"]):
        require(posted[i] == lane and x == 640 + 28*(lane-8.5), "target lane")
        require(previous < begin <= down and up-down >= row["dwell"], "post chronology")
        previous = up
        receipt = row["receipts"][4*i:4*i+4]
        for j, (pid, layer, button, count, number, enter, epoch, end, leave, source) in enumerate(receipt):
            require(pid == row["pid"] and (layer, button) == divmod(j, 2) and count == i+1
                    and source == lane, "native event identity")
            require(begin <= enter <= end <= leave, "receipt chronology")
            errors.append(abs(epoch - (enter+end)/2 - offset))
        d, u, wd, wu = receipt
        require(d[5] <= wd[5] <= wd[8] <= d[8] <= u[5] <= wu[5] <= wu[8] <= u[8], "AppKit order")
        times[lane] = (begin, u[8], u[5]-d[5])
    require(max(errors) < 1000, "clock discrepancy")
    return times, offset, max(errors)


def work(row, offset):
    boot, *jobs = row["worker"]
    ticket = str(boot["pid"])
    require(boot["parent"] == row["pid"] != boot["pid"] and
            boot["ready"] == {"ticket": ticket, "phase": "ready"}, "provider identity")
    a, wall, b = boot["anchor"]
    require(row["start"][0] <= a <= b <= row["post"] and abs(wall-(a+b)/2-offset) < 1000,
            "worker clock")
    letters = ""
    previous = b
    lanes = []
    for i, job in enumerate(jobs, 1):
        request = job["request"]
        lane = request["message"]["lane"]
        require(lane in driver["LANES"], "unknown action")
        topic = TOPICS[(lane-1) % len(TOPICS)]
        require(request == {"from": "shell", "message": dict(lane=lane, seq=i, ticket=ticket, query=topic)},
                "action sequence or query")
        letters += chr(64+lane)
        require(job["result"] == dict(lanes=letters, ticket=ticket, phase="done", count=65536, ids=RANKS[topic]),
                "worker result")
        require(previous <= job["received"] <= job["start"] < job["finish"] <= job["published"]
                and job["cpu_ns"] > 0, "work chronology")
        previous = job["published"]
        lanes.append(lane)
    return jobs, lanes


def dispatch(row, arm, offset):
    presses, early = [], set()
    guarded = None
    pace = None
    for t, kind, value in row["drain"]:
        t -= offset
        if kind == "pace":
            pace = value
            guarded = None
        if kind == "guard":
            require(arm == "candidate" and pace == 10, "invalid guard")
            guarded = (t, value)
        if kind == "press":
            presses.append(t)
        if kind == "early":
            require(guarded and guarded[1] == 65536 and guarded[0] <= presses[-1] <= t
                    and len(presses)-1 not in early, "invalid early action")
            early.add(len(presses)-1)
            guarded = None
    sends = [t-offset for t, kind, who in row["marks"] if kind == "send" and who == "shell"]
    settled = [t-offset for t, kind, who in row["marks"] if kind == "settled" and who == "shell"]
    require(len(presses) == len(sends) == len(settled), "dispatch count")
    require(all(p <= s <= e for p, s, e in zip(presses, sends, settled)), "dispatch order")
    require(all(e <= p for e,p in zip(settled, presses[1:])), "overlapping shell actions")
    return presses, sends, early

def pacing(row, offset):
    start, idle, end = row["post"], row["idle"][2], row["end"][0]
    last = row["posts"][-1][-1]
    require(last + 1500000 <= row["capture_end"][0] and row["capture_end"][2]+250000 <= idle
            and end-idle >= 1000000, "idle coverage")
    route = row["route"]
    require(all(status == 0 for k,t,a,status in route if k in ("tick", "start", "stop")),
            "display link error")
    periods = {a*1e6/b for k,t,a,b in route if k == "period"}
    require(len(periods) == 1, "refresh metadata")
    period = periods.pop()
    ticks = sorted(t for k,t,a,b in route if k == "tick")
    stops = sorted(t for k,t,a,b in route if k == "stop")
    buffers = submit["drawables"](row)
    times = [item["commit"][0] for item in buffers.values()]
    commits = sorted(t for t in times if start <= t < idle)
    gaps = [b-a for a,b in zip(commits, commits[1:])]
    require(gaps and min(gaps) > 0, "commit order")
    frames = row["frames"]
    require(len(frames) == len(row["tags"]) == len(row["samples"]), "capture count")
    numbers = [submit["decode"](tag) for tag in row["tags"]]
    # Match the observer’s launch threshold. The initial color transition can still be running.
    require(frames[0][1] >= 190 and frames[0][4] <= 90 and frames[0][5] >= 190, "initial marker")
    for i, (frame, sample, tag) in enumerate(zip(frames, row["samples"], numbers)):
        require(sample[1]*sample[2]//(1000*sample[3]) == frame[0] == sample[4]*1000000//sample[5],
                "frame metadata")
        if i:
            require(row["samples"][i-1][9] <= sample[7] <= sample[8] <= sample[9], "buffer order")
            require(frame[0] > frames[i-1][0] and tag >= numbers[i-1] and tag in buffers, "frame order")
            require(buffers[tag]["direct"][0] <= sample[7], "capture before presentation call")
    exact = next((i for i,f in enumerate(frames) if f[1:7] == [0,0,255,255,0,0]), None)
    green = exact is not None and all(f[1:7] == [0,0,255,255,0,0] for f in frames[exact:])
    if green:
        require(row["worker"][-1]["finish"] <= buffers[numbers[exact]]["commit"][0], "early green")
    return dict(commits=len(commits), under_period=sum(g < period for g in gaps),
                idle_ticks=sum(idle <= t < end for t in ticks),
                idle_commits=sum(idle <= t < end for t in times), idle_us=end-idle,
                ticks=sum(start <= t < idle for t in ticks), stops=sum(start <= t < idle for t in stops),
                period_us=round(period, 3), min_gap_us=min(gaps), median_gap_us=median(gaps),
                tight_gaps=sum(g < 0.5*period for g in gaps),
                last_commit_us=max(commits)-last, last_tick_us=max(ticks)-last,
                last_stop_us=max(stops)-last, idle_delay_us=idle-last,
                idle_polls=sum(idle <= t-offset < end for t,k,v in row["drain"] if k == "pace"),
                captures=len(frames), green=int(green),
                green_us=row["samples"][exact][7]-last if green else None)


def analyze(row):
    arm = row["arm"].split("-")[1]
    times, offset, error = native(row)
    jobs, lanes = work(row, offset)
    presses, sends, early = dispatch(row, arm, offset)
    require(len(sends) == len(jobs), "provider delivery count")
    waits = [t-offset for t,k,v in row["drain"] if k == "pace" and v == 10 and t-offset >= row["post"]]
    labels = dict(block=row["block"], arm=arm)
    events = []
    for i, (job, lane, press, send) in enumerate(zip(jobs, lanes, presses, sends)):
        post, up, dwell = times[lane]
        require(up <= press <= send <= job["received"], "action timing")
        event = dict(**labels, seq=i+1, lane=lane, expected_seq=driver["LANES"].index(lane)+1,
                     early=int(i in early), down_up_us=dwell, post_up_us=up-post,
                     up_press_us=press-up, up_send_us=send-up, up_start_us=job["start"]-up,
                     up_finish_us=job["finish"]-up, compute_us=job["finish"]-job["start"],
                     busy=int(any(j["start"] <= send < j["finish"] for j in jobs[:i])),
                     outstanding=sum(j["published"] > send for j in jobs[:i]))
        first = next(v for t,k,v in row["drain"] if k == "pace" and t-offset >= up)
        event.update(decision=first, post_send_us=send-post)
        if event["early"]:
            require(first == 10, "unexpected early opportunity")
        events.append(event)
    counts = Counter(lanes)
    latency = sorted(r["up_send_us"] for r in events)
    result = dict(**labels, posts=len(times), actions=len(sends), missed=len(times)-len(counts),
                  duplicates=len(lanes)-len(counts), ordered=int(lanes == driver["LANES"]),
                  waits=len(waits), early=len(early), up_send_us=median(latency), max_up_send_us=max(latency),
                  **pacing(row, offset), busy=sum(r["busy"] for r in events),
                  backlog=max(r["outstanding"] for r in events), error_us=error,
                  up_finish_us=median(e["up_finish_us"] for e in events),
                  restart_waits=sum(e["decision"] == 10 for e in events))
    return result, events


def replay():
    hashes = manifest(RAW / "guest.sha256")
    pinned = manifest(RAW.parent / "drain-async/guest.sha256")
    for name in ("rune-base-parallel", "rune-candidate-parallel", "Observe.m", "guest.sh",
                 "app/providers/searcher/provider.toml"):
        require(hashes[name] == pinned[name], name)
    for name, source in (("app/main.luau", "main.luau"), ("stream.py", "run.py")):
        require(hashlib.sha256((HERE / source).read_bytes()).hexdigest() == hashes[name], name)
    for name, sha in manifest(RAW / "host.sha256").items():
        require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == sha, name)
    for name in ("main.jsonl", "pilot.jsonl", "guest.txt", "toolbox.sha256"):
        require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == hashes[name], name)
    windows, events = [], []
    previous = 0
    for batch, blocks in (("pilot", [-1]), ("main", range(6))):
        submit["frame"]["load_window"](records(RAW / (batch + "-load.jsonl")))
        data = records(RAW / (batch + ".jsonl"))
        expected = [(b, arm) for b in blocks for arm in driver["order"](b)]
        require(len(data) == len(expected), "launch count")
        for row, (block, arm) in zip(data, expected):
            require(previous < row["start"][0] and "failure" not in row and row["block"] == block,
                    "window order")
            previous = row["end"][2]
            require(row["host"] == row["arm"] == f"rune-{arm}-parallel" and
                    row["sha256"] == hashes[row["host"]], "build order")
            require(row["delay_ms"] == 250 and row["dwell"] == 12000 and row["mode"] == "trace"
                    and row["exit"][:2] == [row["pid"], -15], "run parameters")
            trial, clicks = analyze(row)
            if batch == "main":
                windows.append(trial)
                events.extend(clicks)
    return windows, events


def trials():
    return replay()[0]


def events():
    return replay()[1]


def percentile(sample):
    return sorted(sample)[ceil(0.95 * len(sample)) - 1]


def groups():
    windows, clicks = replay()
    result = {}
    for arm in ("base", "candidate"):
        rows = [r for r in windows if r["arm"] == arm]
        inputs = [r for r in clicks if r["arm"] == arm]
        counts = ("posts", "actions", "missed", "duplicates", "ordered", "waits", "early",
                  "commits", "under_period", "tight_gaps", "ticks", "stops", "idle_ticks",
                  "idle_commits", "idle_polls", "idle_us", "busy", "green", "restart_waits")
        totals = {k: sum(r[k] for r in rows) for k in counts}
        result[arm] = dict(n=len(rows), **totals,
            up_send_us=median(e["up_send_us"] for e in inputs),
            p95_up_send_us=percentile([e["up_send_us"] for e in inputs]),
            max_up_send_us=max(e["up_send_us"] for e in inputs),
            up_finish_us=median(e["up_finish_us"] for e in inputs),
            min_gap_us=min(r["min_gap_us"] for r in rows),
            median_gap_us=median(r["median_gap_us"] for r in rows),
            last_commit_us=median(r["last_commit_us"] for r in rows),
            last_tick_us=median(r["last_tick_us"] for r in rows),
            green_us=median(r["green_us"] for r in rows if r["green"]))
    return result


def pairs():
    windows = {(r["arm"],r["block"]):r for r in trials()}
    differences = {}
    for column in ("up_send_us", "max_up_send_us", "up_finish_us", "commits", "ticks",
                   "last_commit_us", "last_tick_us", "green_us"):
        delta = [windows["candidate",b][column] - windows["base",b][column] for b in range(6)]
        differences[column] = dict(median=median(delta), lower=sum(d < 0 for d in delta), deltas=delta)
    return differences


def matched():
    # Hold query and burst position fixed. Treat these as descriptive subgroups.
    index = {(e["block"], e["arm"], e["lane"]): e for e in events()}
    matches = [(index[b, "base", lane], index[b, "candidate", lane])
               for b in range(6) for lane in driver["LANES"]]
    summary = {}
    for label, subset in (
        ("all", matches),
        ("openers", [(a,b) for a,b in matches if a["expected_seq"] in (1,9)]),
        ("later", [(a,b) for a,b in matches if a["expected_seq"] not in (1,9)]),
        ("both_restart_wait", [(a,b) for a,b in matches if a["decision"] == b["decision"] == 10]),
        ("both_running_wait", [(a,b) for a,b in matches if a["decision"] == b["decision"] == 0]),
    ):
        result = dict(n=len(subset))
        for key in ("up_send_us", "up_start_us", "up_finish_us"):
            delta = [b[key]-a[key] for a,b in subset]
            result[key] = median(delta) if delta else None
            result[key + "_lower"] = sum(d < 0 for d in delta)
        summary[label] = result
    return summary


def workload():
    data = records(RAW / "main.jsonl")
    result = {}
    for arm in ("base", "candidate"):
        rows = [r for r in data if r["arm"] == "rune-" + arm + "-parallel"]
        jobs = [j for r in rows for j in r["worker"][1:]]
        posts = [b[2] - a[2] for r in rows for i,(a,b) in
                 enumerate(zip(r["posts"], r["posts"][1:])) if i != 7]
        clicks = [e for r in rows for e in analyze(r)[1]]
        guard = Counter(v for r in rows for t,k,v in r["drain"]
                        if k == "guard" and t >= r["request"][1])
        idle_metal = sum(r["idle"][2] <= t < r["end"][0] for r in rows for _,_,t,_,_ in r["metal"])
        result[arm] = dict(interval_us=median(posts), cpu_us=median(j["cpu_ns"]/1000 for j in jobs),
                           compute_us=median(c["compute_us"] for c in clicks),
                           send_start_us=median(c["up_start_us"]-c["up_send_us"] for c in clicks),
                           prior_unpublished=sum(c["outstanding"] > 0 for c in clicks),
                           backlog=max(c["outstanding"] for c in clicks),
                           guard=dict(guard), idle_metal=idle_metal)
    return result


def csv_text(rows):
    output = io.StringIO()
    writer = csv.DictWriter(output, fieldnames=list(rows[0]), lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    return output.getvalue()


if __name__ == "__main__":
    if sys.argv[1:] == ["--csv"]:
        sys.stdout.write(csv_text(trials()))
    elif sys.argv[1:] == ["--events"]:
        sys.stdout.write(csv_text(events()))
    else:
        print(json.dumps(dict(groups=groups(), pairs=pairs(), matched=matched(), workload=workload()), indent=2))
