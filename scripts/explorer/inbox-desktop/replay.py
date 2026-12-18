"""Replay the desktop Inbox trials. With --observer, decode all PNG pairs again on macOS."""
import argparse
import csv
import gzip
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import sys

from run import digest, journey

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/inbox-desktop"
SHOTS = HERE.parent / "figures/inbox-desktop"
PAIRS = (
    ("initial", "declined"),
    ("declined", "changed"),
    ("changed", "stale"),
    ("stale", "applied"),
    ("applied", "selected"),
    ("selected", "restored"),
    ("stale", "reselected"),
)


def compare(host, observer):
    for before, after in PAIRS:
        paths = [SHOTS / f"{host}-{name}.png" for name in (before, after)]
        diff = json.loads(subprocess.check_output([observer, "diff", *paths]))
        yield dict(before=before, after=after, **(diff or {"count": 0}))


def verify(host, trial, hashes):
    if (not trial["complete"] or trial["host"] != host
            or trial["driver"] != hashes["run.py"] or trial["observer"] != hashes["observe"]
            or trial["binary"] != hashes["inbox-" + host]):
        raise ValueError(f"{host}: wrong build or unfinished trace")
    previous = 0
    points = []
    sizes = set()
    events = trial["events"]
    if [(e["kind"], e["value"]) for e in events] != list(journey()):
        raise ValueError(f"{host}: unexpected review conversation")
    for e in events:
        if e["us"] < previous:
            raise ValueError("event time moved backwards")
        previous = e["us"]
        if e["kind"] == "capture":
            path = SHOTS / f'{host}-{e["value"]}.png'
            if digest(path) != e["sha256"]:
                raise ValueError(f"wrong image for {path.name}")
            sizes.add(struct.unpack(">II", path.read_bytes()[16:24]))
        elif e["kind"] == "click":
            points.append(e["point"])
    (width, height), = sizes
    if not all(0 < p["x"] < width for p in points):
        raise ValueError("click outside image")
    kai, nora, amir, again = [p["y"] for p in points]
    if not (0 < kai < nora < amir < height and abs(again - nora) < 8):
        raise ValueError("expected distinct rows and a return to the third")
    return kai, nora, amir


def inputs(label):
    return {name: sha for sha, name in (
        line.split() for line in (RAW / f"{label}.sha256").read_text().splitlines()
    )}


def pilots():
    original = json.loads(gzip.decompress((RAW / "pilot-sources.json.gz").read_bytes()))
    for name, text in original.items():
        if hashlib.sha256(text.encode()).hexdigest() != inputs("pilot")[name]:
            raise ValueError(f"changed pilot source {name}")
    strict = gzip.decompress((RAW / "strict.swift.gz").read_bytes())
    if hashlib.sha256(strict).hexdigest() != inputs("strict")["observe.swift"]:
        raise ValueError("changed calibration observer")
    for label in ("pilot", "strict"):
        hashes = inputs(label)
        for host in ("gpui", "rune"):
            name = f"{host}-{label}"
            run = json.loads((RAW / f"{name}.json").read_bytes())
            if (run["binary"] != hashes["inbox-" + host] or run["driver"] != hashes["run.py"]
                    or run["observer"] != hashes["observe"]):
                raise ValueError(f"{name}: wrong inputs")
            for e in run["events"]:
                if e.get("kind") == "capture" and digest(SHOTS / f'{name}-{e["value"]}.png') != e["sha256"]:
                    raise ValueError(f"{name}: changed image")
            if label == "strict" and host == "gpui":
                if not run["complete"]:
                    raise ValueError("missing GPUI calibration")
            elif run["complete"] or run["events"][-1] != {"failed": "click", "code": -5 if label == "pilot" else 7}:
                raise ValueError(f"{name}: lost failure")


def replay(observer):
    pilots()
    hashes = inputs("inputs")
    for script in ("run.py", "observe.swift"):
        if hashes[script] != digest(HERE / script):
            raise ValueError(f"wrong input {script}")
    yield ["host", "command", "response", "round_trip_us"]
    for host in ("gpui", "rune"):
        trial = json.loads((RAW / f"{host}.json").read_text())
        build = RAW.parent / "second-review" / f"{host}-examples-final.log"
        if f'{trial["binary"]}  <handoff>/inbox-{host}-wired' not in build.read_text():
            raise ValueError(f"{host}: binary differs from reviewed build")
        kai, nora, amir = verify(host, trial, hashes)
        diffs = json.loads((RAW / f"{host}-pixels.json").read_text())
        if observer and diffs != list(compare(host, observer)):
            raise ValueError(f"{host}: changed pixels")
        if [(d["before"], d["after"]) for d in diffs] != list(PAIRS):
            raise ValueError("missing pixel comparison")
        for i in (0, 2, 6):
            if diffs[i]["count"] != 0:
                raise ValueError(f"{host}: unexpected change {diffs[i]}")
        for i, y1, y2 in ((1, kai, nora), (4, nora, amir)):
            d = diffs[i]
            if not (d["top"] <= y1 < y2 <= d["bottom"] and d["count"] > 0):
                raise ValueError(f"{host}: missing selection change")
        for i in (3, 5):
            d = diffs[i]
            if not (d["count"] > 0 and kai < d["top"] <= d["bottom"] < nora):
                raise ValueError(f"{host}: change outside draft preview")
        if any(diffs[3][key] != diffs[5][key] for key in ("count", "top", "bottom", "left", "right")):
            raise ValueError(f"{host}: undo differs from apply")
        for command, reply in zip(trial["events"], trial["events"][1:]):
            if command["kind"] == "command":
                yield [host, command["value"], reply["value"], reply["us"] - command["us"]]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--observer", type=Path)
    args = parser.parse_args()
    csv.writer(sys.stdout, lineterminator="\n").writerows(replay(args.observer))
