"""Validate the real guest samples and print paired distributions in milliseconds."""

import csv
import json
from math import ceil
from pathlib import Path
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "presentation"))
from pixel_report import crossing

RAW = HERE.parent / "raw" / "desktop"
ARMS = [(False, False), (True, False), (True, True), (False, True)]


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def read(path):
    return [json.loads(line) for line in path.read_text().splitlines()]


def summary(label, metric, values):
    ordered = sorted(values)
    p95, p99 = (ordered[ceil(len(values) * p) - 1] for p in (.95, .99))
    return [label, metric, len(values), min(values), round(median(values), 7),
            p95, p99, max(values)]


def report(raw):
    samples = {}
    binaries = {}
    for line in (raw / "builds.sha256").read_text().splitlines():
        digest, name = line.split()
        if name in {"gpui", "rune"}:
            binaries[name] = digest
    require(binaries.keys() == {"gpui", "rune"}, "missing release hashes")
    rpc = {}
    previous = 0
    processes = set()
    for block in range(4):
        rows = read(raw / f"block{block}.jsonl")
        hosts = ["rune", "gpui"] if block % 2 else ["gpui", "rune"]
        order = [(host, *ARMS[(i + block) % 4]) for host in hosts for i in range(4)]
        require(len(rows) == len(order), "incomplete block")
        for row, arm in zip(rows, order):
            host, active, stalled = arm
            require((row["host"], row["active"], row["stalled"]) == arm
                    and row["block"] == block, "wrong arm")
            require(binaries[host] == row["sha256"]
                    and row["pid"] not in processes, "build or PID changed")
            processes.add(row["pid"])
            require(previous < row["start"] < row["visible"]
                    and (row["x"], row["y"]) == (640, 116 if host == "gpui" else 84), "wrong launch")
            idle = row["idle"]
            before, after = idle["before"], idle["after"]
            times = idle["complete_us"]
            require(row["visible"] < times[0] < before["us"]
                    and after["us"] - before["us"] >= 1_000_000, "invalid idle")
            released, ack = row["gate"]
            require(row["start"] < row["waiting"] < released < ack and row["waiting"] < before["us"]
                    and (stalled or ack < before["us"]), "unverified provider")
            previous = after["us"]
            arm_data = samples.setdefault(arm, {})
            arm_data[block, -1] = dict(
                launch=(row["visible"] - row["start"]) / 1000,
                complete=sum(before["us"] <= t <= after["us"] for t in times),
                interrupt=after["interrupt"] - before["interrupt"],
                package=after["package"] - before["package"],
                cpu_raw=sum(after[k] - before[k] for k in ("user_ns", "system_ns")),
                gate=(ack - released) / 1000,
            )
            require(len(row["traces"]) == 9, "missing clicks")
            for click, trace in enumerate(row["traces"]):
                require(previous < min(trace["post"], trace["frames"][0][0]), "overlapping clicks")
                timing = crossing(trace, click % 2 == 0, picked=True)
                previous = trace["frames"][-1][0]
                requests = trace["requests"]
                require(len(requests) == (3 if active else 0), "wrong request count")
                last = trace["post"]
                for start, sent, end, stale in requests:
                    require(last <= start < sent < end < previous and type(stale) is bool,
                            "bad request interval")
                    last = end
                if requests:
                    rpc.setdefault(arm, []).extend((r[2] - r[0]) / 1000 for r in requests)
                    stats = arm_data[block, -1]
                    stats.setdefault("stale", 0)
                    stats.setdefault("before_first", 0)
                    stats["stale"] += sum(q[3] for q in requests)
                    stats["before_first"] += requests[0][2] < trace["post"] + timing["first"]
                arm_data[block, click] = {k: timing[k] / 1000 for k in ("first", "near")}
            require(not stalled or previous < released, "stall ended early")
    require(len(set(binaries.values())) == 2, "identical binaries")
    for host in ("gpui", "rune"):
        for active, stalled in ARMS:
            data = samples[host, active, stalled]
            label = f"{host}-{'active' if active else 'quiet'}-{'blocked' if stalled else 'done'}"
            for metric in data[0, -1]:
                yield summary(label, metric, [data[b, -1][metric] for b in range(4)])
            for metric in ("first", "near"):
                yield summary(label, "initial_" + metric, [data[b, 0][metric] for b in range(4)])
                warm = [k for k in data if k[1] > 0]
                yield summary(label, metric, [data[k][metric] for k in warm])
                for include, name, other in [(active, "traffic", (host, False, stalled)),
                                             (stalled, "stall", (host, active, False))]:
                    if include:
                        yield summary(label, name + "_" + metric,
                                      [round(data[k][metric] - samples[other][k][metric], 3)
                                       for k in warm])
            if active:
                yield summary(label, "request_pair", rpc[host, active, stalled])
        cold = []
        for row in read(raw / "extras.jsonl"):
            require(row["sha256"] == binaries[row["host"]], "wrong extras build")
            if row["host"] == host and "visible" in row:
                require(row["pair"] == len(cold) and row["visible"] > row["start"], "bad start")
                cold.append((row["visible"] - row["start"]) / 1000)
        require(len(cold) == 6, "missing starts")
        yield summary(host, "minimal", cold)


if __name__ == "__main__":
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["arm", "metric", "n", "min", "median", "p95", "p99", "max"])
    writer.writerows(report(RAW))
