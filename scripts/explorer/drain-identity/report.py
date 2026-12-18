"""Offline correlation of native gesture IDs, input guards, handler order and worker replies."""
from collections import Counter
import hashlib
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/drain-identity"
driver = runpy.run_path(str(HERE / "run.py"))
control = runpy.run_path(str(HERE.parent / "drain-control/report.py"))
stream = control["stream"]
require, records, manifest = stream["require"], stream["records"], stream["manifest"]
csv_text = stream["csv_text"]


def snapshots(row, labels):
    entries = [(t,v) for t,kind,v in row["drain"] if kind == "guard"]
    require(entries == [(t,v) for t,v,_ in row["guards"]], "missing queue snapshot")
    result = []
    for t, encoded, names in row["guards"]:
        size, flags = divmod(encoded, 65536)
        require(len(names) == size, "queue length")
        typed = [name.split(":") for name in names]
        require(all(len(parts) == 2 and parts[0] and parts[1] in ("S","D","N") for parts in typed),
                "stamp relation")
        require(not typed or typed[0][1] != "D", "first stamp")
        primary = size > 0 and typed[0][0] == "PressPrimary"
        require(primary == (flags & 512 == 0), "primary guard")
        result.append(dict(**labels, stamp=t, size=size, flags=flags, order=",".join(names)))
    return result


def analyze(row):
    labels = dict(block=row["block"], motion=row["explicit"], service_ms=row["service_ms"])
    guards = snapshots(row, labels)
    if labels["motion"]:
        moves = control["movement"](row, labels)
    else:
        require(not row["moves"] and not row["motion"], "explicit move in control")
        moves = []
    # Keep every guard in the evidence, including a non-press not paired
    # with a recorded pace stamp. The older press validator requires a pair.
    unpaired = []
    pace = None
    for t,kind,value in row["drain"]:
        if kind == "pace":
            pace = value
        if kind == "guard" and pace != 10:
            snapshot = next(g for g in guards if g["stamp"] == t)
            require(snapshot["order"] == "Hover:S" and value == 66048, "unpaired press guard")
            a,epoch,b = row["request"]
            at = t-epoch+(a+b)/2
            require(row["receipts"][29][8] < at < row["receipts"][33][5], "unpaired outside burst gap")
            unpaired.append(t)
    for guard in guards:
        guard["unpaired"] = int(guard["stamp"] in unpaired)
    checked = [e for e in row["drain"] if not (e[1] == "guard" and e[0] in unpaired)]
    trial, events = stream["analyze"](dict(row, drain=checked))
    trial.pop("arm")
    rows = []
    x,y,z = row["request"]
    offset = y-(x+z)/2
    # The raw 'action ' substring also includes lower-case 'interaction ' marks.
    # Probe labels always start with an upper-case Rust variant name.
    runs = [(t,name) for t,name in row["ran"] if name[0].isupper()]
    require(all(a[0] <= b[0] for a,b in zip(runs,runs[1:])), "action chronology")
    primary = [i for i,(_,name) in enumerate(runs) if name == "PressPrimary"]
    presses = [t for t,k,v in row["drain"] if k == "press"]
    require(len(primary) == len(events) == len(presses), "primary action count")
    for i, (event, press, index, job) in enumerate(zip(events,presses,primary,row["worker"][1:])):
        require(job["start"] + row["service_ms"]*1000 == job["deadline"] <= job["finish"],
                "service deadline")
        origin = row["receipts"][4*i+1][8]
        require(origin <= runs[index][0]-offset <= press-offset, "handler order")
        require(event["expected_seq"] == i+1, "action order")
        # Link only guards before this handler and after the corresponding application return.
        candidates = [g for g in guards if origin <= g["stamp"]-offset <= runs[index][0]-offset]
        require(len(candidates) == int(event["decision"] == 10), "release guard count")
        size, flags, names, executed = 0, None, [], []
        if candidates:
            guard, = candidates
            size, flags = guard["size"], guard["flags"]
            names = guard["order"].split(",") if size else []
            executed = [name for t,name in runs if t >= guard["stamp"]][:size]
            require(not event["early"] or (size == 1 and flags == 0), "guard bypass")
        before = [(tag,leave) for layer,tag,enter,leave in row["motion"] if layer == 0 and candidates
                  and origin <= enter <= leave <= guard["stamp"]-offset]
        run_times = [t-offset-origin for t,_ in runs if candidates and t >= guard["stamp"]][:size]
        event.pop("arm")
        event.pop("block")
        rows.append(dict(**labels, **event, size=size, flags=flags,
                         first=names[0].split(":")[0] if names else "",
                         second=names[1].split(":")[0] if size >= 2 else "",
                         stamps="".join(n.split(":")[1] for n in names),
                         ran=",".join(executed), order_match=int(executed == [n.split(":")[0] for n in names]),
                         receipt_us=origin, move_before_guard=len(before), move_tag=before[-1][0] if before else None,
                         move_return_us=before[-1][1]-origin if before else None,
                         guard_us=guard["stamp"]-offset-origin if candidates else None,
                         first_run_us=run_times[0] if run_times else None,
                         second_run_us=run_times[1] if len(run_times)>1 else None,
                         worker_pid=row["worker"][0]["pid"],
                         up_read_us=job["received"]-origin, up_publish_us=job["published"]-origin))
    trial.update(motion=labels["motion"], service_ms=labels["service_ms"],
                 two=sum(e["size"] == 2 for e in rows), guards=len(guards),
                 clear_two=sum(e["size"] == 2 and not e["flags"] for e in rows),
                 guard_two=sum(g["size"] == 2 for g in guards),
                 moves=len(moves), app_moves=sum(m["app"] for m in moves),
                 window_moves=sum(m["window"] for m in moves),
                 duplicate_moves=sum(max(m["app"]-1,0) for m in moves),
                 outside_moves=sum(m["outside"] for m in moves),
                 reversed_moves=sum(m["backwards"] for m in moves))
    return trial, rows, guards

def verify():
    hashes = manifest(RAW / "guest.sha256")
    old = manifest(RAW.parent / "drain-control/guest.sha256")
    for name in ("app/main.luau", "app/providers/searcher/worker.py", "app/providers/searcher/provider.toml",
                 "Observe.m", "Receipt.m", "stamps.swift", "guest.sh"):
        require(hashes[name] == old[name], name)
    require(hashes["rune-candidate-parallel"] == manifest(RAW / "build.sha256")["candidate"], "candidate")
    require(hashlib.sha256((HERE / "run.py").read_bytes()).hexdigest() == hashes["stream.py"], "schedule")
    for name, digest in manifest(RAW / "host.sha256").items():
        require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == digest, name)
    for name in ("pilot.jsonl", "first.jsonl", "second.jsonl", "guest.txt", "toolbox.sha256"):
        require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == hashes[name], name)
    return hashes


def replay():
    hashes = verify()
    results = ([], [], [])
    previous = 0
    for batch, blocks in driver["BATCHES"].items():
        stream["submit"]["frame"]["load_window"](records(RAW / (batch+"-load.jsonl")))
        rows = records(RAW / (batch+".jsonl"))
        order = [(block,s,m) for block in blocks for s,m in driver["order"](block)]
        require(len(rows) == len(order), "batch length")
        for row, expected in zip(rows,order):
            require((row["block"],row["service_ms"],row["explicit"]) == expected, "cell order")
            require(row["arm"] == row["host"] == "rune-candidate-parallel" and row["sha256"] == hashes[row["host"]],
                    "binary")
            require("failure" not in row and row["delay_ms"] == 250 and row["dwell"] == 12000
                    and row["mode"] == "trace" and row["exit"][:2] == [row["pid"], -15], "launch")
            require(previous < row["start"][0], "window order")
            previous = row["end"][2]
            trial, events, guards = analyze(row)
            if expected[0] >= 0:
                results[0].append(trial)
                results[1].extend(events)
                results[2].extend(guards)
    return results


def trials():
    return replay()[0]


def events():
    return replay()[1]


def guards():
    return replay()[2]


def groups():
    trials, events, _ = replay()
    summary = {}
    for service, motion in driver["CELLS"]:
        windows = [r for r in trials if (r["service_ms"],r["motion"]) == (service,motion)]
        sample = [r for r in events if (r["service_ms"],r["motion"]) == (service,motion)]
        counts = ("posts","actions","ordered","missed","duplicates","early","two","restart_waits","guard_two",
                  "guards","clear_two","moves","app_moves","window_moves","duplicate_moves","outside_moves","reversed_moves",
                  "green","idle_us","idle_ticks","idle_commits","idle_polls","ticks","commits","tight_gaps")
        stats = {key:sum(r[key] for r in windows) for key in counts}
        names = Counter(r["first"]+","+r["second"] for r in sample if r["size"] == 2)
        stats.update(n=len(windows), order=dict(names), min_gap_us=min(r["min_gap_us"] for r in windows))
        for key in ("up_send_us","up_start_us","up_finish_us"):
            stats[key] = median(r[key] for r in sample)
        summary[f"{'motion' if motion else 'control'}-{service}"] = stats
    return summary


if __name__ == "__main__":
    table = {"--csv":trials, "--events":events, "--guards":guards}
    if len(sys.argv) == 2 and sys.argv[1] in table:
        sys.stdout.write(csv_text(table[sys.argv[1]]()))
    else:
        print(json.dumps(groups(), indent=2))
