"""Join the two-window VM experiment within one renderer process at a time."""

import argparse
import csv
from pathlib import Path
import re
import sys

BUILDS = ("before-a", "after-a", "after-b", "before-b")
LIFETIMES = ("first", "second")
HOSTS = ("gpui", "rune")
STAGES = ("requested", "started", "ready", "published", "accepted", "applied")


def clicks(path):
    previous = 0
    for index, line in enumerate(path.read_text().splitlines(), start=1):
        tag, number, wall, posted, displayed, pts, ink, peer = line.split()
        wall, posted, displayed, pts = map(int, (wall, posted, displayed, pts))
        if (tag != "pair" or int(number) != index or posted <= previous
                or not 0 < displayed - posted < 750_000
                or not 0.03 <= float(ink) <= 1 or not 0 <= float(peer) < 0.003):
            raise ValueError(f"{path}: invalid sample {line}")
        previous = displayed
        yield dict(sample=index - 1, posted_us=wall, uptime_us=posted, display_us=displayed,
                   pts_us=pts, visible_us=displayed - posted, ink=ink, peer=peer)
    if not previous or index < 2:
        raise ValueError(f"{path}: expected warmup and samples")


def events(lines):
    for line in lines:
        fields = dict(re.findall(r'(\w+)=([^\s]+)', line))
        if "at_us" in fields and "stage" in fields:
            yield {k: v.strip('"') for k, v in fields.items()}


def only(records, stage):
    matches = [r for r in records if r["stage"] == stage]
    if len(matches) != 1:
        raise ValueError(f"expected one {stage}, got {len(matches)}")
    return matches[0]


def join(sample, log, host):
    start = sample["posted_us"]
    observed = [r for r in log if 0 <= int(r["at_us"]) - start <= sample["visible_us"]]
    sent = only([r for r in observed if r.get("provider") == "files"
                 and r.get("owner") == "explorer"], "enqueue")
    dispatch = sent["dispatch"]
    if not re.fullmatch(r"Some\([1-9]\d*\)", dispatch):
        raise ValueError(f"missing dispatch at {start}")
    reply = [r for r in observed if r.get("dispatch") == dispatch]
    receive = only([r for r in reply if r.get("provider") == "files"], "receive")
    accepted = only([r for r in reply if r.get("scope") == "files"], "accepted")
    identity = {k: accepted[k] for k in ("worker", "request", "generation")}
    if not re.fullmatch(r"Some\(ThreadId\(\d+\)\)", identity["worker"]):
        raise ValueError("missing worker")
    scoped = [r for r in reply if r.get("scope") == "files"]
    stages = {s: only(scoped, s) for s in STAGES}
    if any(not identity.items() <= r.items() for r in stages.values()):
        raise ValueError("inconsistent revision")
    # A closed tree can be redrawn by input before the worker returns.
    # Resolve the earliest draw of the very same expanded dependency.
    draws = [r for r in observed if r["stage"] == "observed_draw" and r["renderer"] == host
             and r["rows"] == "10001"]
    if not draws or any(r["dispatch"] != dispatch or not identity.items() <= r.items()
                        for r in draws) or len({r["window"] for r in draws}) != 1:
        raise ValueError(f"{host}: missing or ambiguous expanded draw for {dispatch} {identity}")
    draw = min(draws, key=lambda r: int(r["at_us"]))
    offsets = {k: int(r["at_us"]) - start for k, r in
               dict(enqueue=sent, receive=receive, **stages).items()}
    offsets.update(built=int(draw["built_us"]) - start, observed_draw=int(draw["at_us"]) - start)
    if list(offsets.values()) != sorted(offsets.values()):
        raise ValueError(f"out-of-order stages {offsets}")
    return dict(origin=sent["window"], window=draw["window"], dispatch=dispatch,
                **identity, **offsets)


def collect(folder, trace):
    for host in HOSTS:
        log = list(events((folder / f"{host}.log").read_text().splitlines())) if trace else []
        workers = set()
        dispatches = set()
        windows = set()
        end = 0
        for batch in LIFETIMES if trace else BUILDS:
            group = set()
            path = folder / f"{host}-{batch}.txt"
            rows = list(clicks(path))
            if len(rows) != (4 if trace else 6) or rows[0]["uptime_us"] <= end:
                raise ValueError(f"{path}: incomplete or out-of-order batch")
            end = rows[-1]["display_us"]
            for sample in rows:
                extra = {}
                if trace:
                    extra = join(sample, log, host)
                    windows.add((extra["origin"], extra["window"]))
                    group.add(extra["worker"])
                    if extra["dispatch"] in dispatches:
                        raise ValueError("dispatch reused")
                    dispatches.add(extra["dispatch"])
                yield dict(host=host, batch=batch, **sample, **extra)
            if trace and (len(group) != 1 or workers & group or len(windows) != 1):
                raise ValueError(f"{host}: expected distinct lifetimes in one window")
            workers.update(group)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--trace", action="store_true")
    args = parser.parse_args()
    samples = list(collect(args.folder, args.trace))
    output = csv.DictWriter(sys.stdout, fieldnames=samples[0].keys(), lineterminator="\n")
    output.writeheader()
    output.writerows(samples)
