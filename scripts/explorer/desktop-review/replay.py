"""Verify review receipts and their associated screenshots without launching either app."""
import csv
import hashlib
import json
from pathlib import Path
import sys


HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/desktop-review"
FIGURES = HERE.parent / "figures/desktop-review"
OLD = "No matching commands"
NEW = "No commands found"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def sequence(pilot):
    yield "reply", "connected"
    if not pilot:
        yield "capture", "instructions"
    yield "keys", "open"
    yield "keys", "exp"
    yield "capture", "initial"
    for n, decision in enumerate(("decline", "approve", "approve", "approve"), 1):
        undo = n == 4
        current, proposed = (NEW, OLD) if undo else (OLD, NEW)
        direction = "undo" if undo else "apply"
        yield "command", "undo" if undo else "preview"
        yield "reply", f'ready {n} {direction} "{current}" -> "{proposed}"'
        if n == 2:
            yield "keys", "o"
            yield "capture", "stale"
        yield "command", f"{decision} {n}"
        if n == 1:
            yield "reply", "declined 1"
        elif n == 2:
            yield "reply", "stale 2"
        else:
            yield "reply", f"written {n}"
            yield "command", "status"
            yield "reply", "loaded original" if undo else "loaded applied"
            yield "keys", "s" if undo else "rt"
            yield "capture", "restored" if undo else "applied"


def validate(name, trial):
    previous = -1
    observed = []
    for event in trial["events"]:
        if not previous <= event["us"] <= trial["ended"] - trial["start"]:
            raise ValueError(f"{name}: event clock")
        previous = event["us"]
        kind, = set(event) - {"us", "sha256"}
        value = event[kind]
        if kind == "capture":
            path = FIGURES / f"{name}-{value}.png"
            if event["sha256"] != digest(path):
                raise ValueError(f"{name}: screenshot mismatch")
        observed.append((kind, value.split(" | ")[0] if kind == "reply" else value))
    if trial["complete"] and observed != list(sequence(name in ("gpui2", "rune2"))):
        raise ValueError(f"{name}: unexpected review flow")
    if not trial["complete"] and name not in ("gpui0", "gpui1", "rune1"):
        raise ValueError(f"{name}: missing completion")


def replay():
    for path in sorted(RAW.glob("*.json")):
        if path.stem in ("gpui", "rune"):
            continue
        validate(path.stem, json.loads(path.read_bytes()))
    hashes = {name: sha for sha, name in (
        line.split() for line in (RAW / "inputs.sha256").read_text().splitlines()
    )}
    for script in ("run.py", "observe.swift"):
        if hashes[script] != digest(HERE / script):
            raise ValueError(f"changed {script}")
    yield ["host", "command", "response", "round_trip_us"]
    for host in ("gpui", "rune"):
        row = json.loads((RAW / f"{host}.json").read_bytes())
        if (row["host"] != host or row["binary"] != hashes["cairn-" + host]
                or row["observer"] != hashes["observe"] or row["driver"] != hashes["run.py"]):
            raise ValueError(f"{host}: mismatched inputs")
        validate(host, row)
        events = row["events"]
        for command, reply in zip(events, events[1:]):
            if "command" in command:
                yield [host, command["command"], reply["reply"].split(" | ")[0],
                       reply["us"] - command["us"]]


if __name__ == "__main__":
    csv.writer(sys.stdout, lineterminator="\n").writerows(replay())
