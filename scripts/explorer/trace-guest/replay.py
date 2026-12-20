"""Validate native delivery independently of the Rust logging under test."""
import csv
import hashlib
import io
from pathlib import Path
import re
import runpy
import sys

KIT = Path(__file__).resolve().parents[1]
RAW = KIT / "raw/trace-guest"
arrival = runpy.run_path(str(KIT / "drain-arrival/report.py"))
stream = arrival["stream"]
schedule = arrival["driver"]
require = stream["require"]
LINE = r"drain (\d+) (pace|guard|early|press) (\d+)"


def analyze(row):
    mode = row["arm"].split("-")[1]
    require("failure" not in row and row["exit"][:2] == [row["pid"], -15], "guest exit")
    times, offset, error = stream["native"](row)
    jobs, lanes = stream["work"](row, offset)
    require(lanes == schedule["LANES"], "work lost, repeated or reordered")
    require(row["due"] == [row["epoch"] + d for d in schedule["OFFSETS"]], "arrival schedule")
    require(all(j["deadline"] == j["start"] + row["service_ms"] * 1000 <= j["finish"]
                for j in jobs), "service deadline")
    trace = row["stderr"]
    items = [[int(t), kind, int(v)] for t, kind, v in re.findall(LINE, trace)]
    require(items == row["drain"], "parser mismatch")
    interrupted = [line for line in trace.splitlines() if "drain " in line and not re.fullmatch(LINE, line)]
    sends = [t-offset for t,k,s in row["marks"] if k == "send" and s == "shell"]
    settled = [t-offset for t,k,s in row["marks"] if k == "settled" and s == "shell"]
    require(len(sends) == len(settled) == len(lanes), "shell action count")
    events = []
    previous_end = 0
    for i, (lane, send, end, job) in enumerate(zip(lanes, sends, settled, jobs, strict=True)):
        post, up, _ = times[lane]
        limit = times[lanes[i+1]][1] if i+1 < len(lanes) else row["end"][0]
        require(row["due"][i] <= post <= up <= send <= end and previous_end <= send <= job["received"],
                "native action order")
        # Two releases can enter the same pump. Only the first press owns
        # the shared pace record, and each press owns a distinct send.
        shared = up < previous_end
        before = [(k,v) for t,k,v in items if max(previous_end, up) <= t-offset <= send]
        previous_end = end
        early = [t for t,k,v in items if k == "early" and end <= t-offset < limit]
        require(len(early) <= 1, "duplicate early")
        names = [k for k,v in before]
        if early:
            require(all((k,v) in (("pace",10),("guard",65536),("press",0)) for k,v in before),
                    "early guard violation")
        expected = ("pace", "guard", "press") if early else ("pace", "press")
        if shared:
            require(events and "pace" in events[-1]["chain"] and not early, "shared pump")
            expected = ("press",)
        missing = [kind for kind in expected if kind not in names]
        events.append(dict(block=row["block"], service_ms=row["service_ms"], mode=mode, seq=i+1,
                           early=int(bool(early)), shared=int(shared), chain=" ".join(names), missing=" ".join(missing)))
    require(sum(e["early"] for e in events) == sum(k=="early" for t,k,v in items), "orphan early")
    summary = dict(block=row["block"], service_ms=row["service_ms"], mode=mode, delivered=len(events),
                   early=sum(e["early"] for e in events), gaps=sum(bool(e["missing"]) for e in events),
                   mixed=len(interrupted), records=len(items), clock_error_us=error)
    return summary, events


def table(rows):
    output = io.StringIO()
    writer = csv.DictWriter(output, fieldnames=list(rows[0]), lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    return output.getvalue()


def replay():
    hashes = stream["manifest"](RAW / "guest.sha256")
    previous = stream["manifest"](RAW.parent / "drain-arrival/guest.sha256")
    require(hashes["rune-original-parallel"] == previous["rune-candidate-parallel"], "original host")
    require(hashes["rune-original-parallel"] != hashes["rune-buffered-parallel"], "same build")
    for name in ("Observe.m", "Receipt.m", "gesture.swift", "stamps.swift", "app/main.luau",
                 "app/providers/searcher/worker.py", "app/providers/searcher/provider.toml"):
        require(hashes[name] == previous[name], name)
    payload = stream["manifest"](RAW / "payload.sha256")
    for name, digest in hashes.items():
        if name in payload:
            require(digest == payload[name], name)
        if (RAW / name).is_file():
            require(hashlib.sha256((RAW / name).read_bytes()).hexdigest() == digest, name)
    summaries, events = [], []
    for batch in ("pilot", "first", "second"):
        rows = stream["records"](RAW / (batch + ".jsonl"))
        plan = [(n, s, "original" if a == "base" else "buffered")
                for n in schedule["BATCHES"][batch] for a,s in schedule["order"](n)]
        for row, key in zip(rows, plan, strict=True):
            require(row["sha256"] == hashes[row["arm"]], "binary mismatch")
            summary, clicks = analyze(row)
            require((row["block"], row["service_ms"], summary["mode"]) == key, "order")
            summaries.append(summary)
            events.extend(clicks)
    return {"windows.csv": table(summaries), "events.csv": table(events)}


if __name__ == "__main__":
    for name, data in replay().items():
        if sys.argv[1:] == ["--write"]:
            with (RAW / name).open("x") as output:
                output.write(data)
        else:
            require((RAW / name).read_text() == data, name)
            print(name, len(data.splitlines()) - 1)
