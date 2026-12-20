"""Replay guest clicks. All durations are microseconds, including signed differences."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/startup-dispatch"
driver = runpy.run_path(str(HERE / "dispatch.py"))
memory = runpy.run_path(str(HERE.parent / "launch-memory/report.py"))
require = memory["require"]
HOSTS = driver["HOSTS"]
order = driver["order"]
FILES = ("pilot.jsonl", "blocks-a.jsonl", "blocks-b.jsonl")


def digest(content):
    return hashlib.sha256(content).hexdigest()


def verify():
    manifest = (RAW / "guest.sha256").read_text()
    pinned = (RAW.parent / "launch-memory/guest.sha256").read_text()
    require(manifest.startswith(pinned), "pinned assets changed")
    hashes = {file: sha for sha, file in (line.split() for line in manifest.splitlines())}
    base = (HERE.parent / "launch-memory/run.py").read_bytes()
    trial = driver["with_delay"](base.decode()).encode()
    require(digest(base) == hashes["run.py"], "driver mismatch")
    require(digest(trial) == hashes["dispatch_trial.py"], "delay patch mismatch")
    require(digest((HERE / "dispatch.py").read_bytes()) == hashes["dispatch.py"], "order mismatch")
    for path in FILES:
        require(digest((RAW / path).read_bytes()) == hashes[path], path)
    return hashes


def intervals(row):
    record = memory["measurements"](row)
    request = row["request"]
    wait = request[0] - row["marker_memory"][1]
    intended = row["delay_ms"] * 1000
    # A real sleep can overshoot under load. Preserve it and report the actual interval.
    require(wait >= intended and (intended or wait < 1000000), "missed delay")
    first, sent = record["first"], record["dispatch"]
    require(0 <= sent <= first, "dispatch after visible change")
    result = dict(marker=record["marker"], marker_to_post=row["post"] - row["marker"][0],
                  wait=wait, dispatch=sent, dispatch_to_first=first-sent, first=first,
                  exact=record["exact"], drift=record["drift"], bracket=record["bracket"])
    times = [t for t, stage, owner in row["marks"] if owner == "shell" and stage in ("send", "settled")]
    result["shell_settle"] = times[1] - times[0]
    if not row["arm"].startswith("gpui"):
        ready = [t for t, label in row["startup"] if label == "ready"]
        require(len(ready) == 1, "missing Rune callback")
        result["post_to_ready"] = ready[0] - times[0] + sent
        result["ready_to_dispatch"] = times[0] - ready[0]
    return result


def records(name):
    return [json.loads(line) for line in (RAW / name).read_text().splitlines()]


def validate(rows, indices, hashes):
    expected = [(i, host, delay) for i in indices for host, delay in order(i)]
    actual = [(r["block"], r["arm"], r["delay_ms"]) for r in rows]
    require(actual == expected, "wrong block, build or delay order")
    require(len({r["pid"] for r in rows}) == len(rows), "repeated PID")
    previous = 0
    data = {}
    for row in rows:
        arm = row["arm"]
        host = "rune" if arm == "defer" else arm
        require(row["host"] == host and row["sha256"] == hashes[host], "wrong executable")
        require("failure" not in row and row["start"][0] > previous, "overlap or failure")
        previous = row["end"][2]
        name = arm + ("-later" if row["delay_ms"] else "-now")
        data.setdefault(name, {})[row["block"]] = intervals(row)
    return data


def difference(a, b):
    require(a.keys() == b.keys(), "unpaired blocks")
    return {i: {key: v - b[i][key] for key, v in record.items()} for i, record in a.items()}


def comparisons(data):
    yield from data.items()
    delay = {host: difference(data[host + "-later"], data[host + "-now"]) for host in HOSTS}
    for host, changes in delay.items():
        yield host + "-later-minus-now", changes
    for control in ("defer", "rune"):
        for period in ("-now", "-later"):
            yield "parallel-minus-" + control + period, difference(
                data["rune-parallel" + period], data[control + period])
        yield "parallel-minus-" + control + "-delay-effect", difference(
            delay["rune-parallel"], delay[control])


def groups():
    hashes = verify()
    validate(records(FILES[0]), [-1], hashes)
    data = validate(records(FILES[1]) + records(FILES[2]), range(8), hashes)
    yield from comparisons(data)


def campaign():
    for name, samples in groups():
        for metric in samples[0]:
            values = [item[metric] for item in samples.values()]
            yield [name, metric, len(values), min(values), median(values), max(values),
                   sum(v < 0 for v in values)]


def sensitivity():
    """Descriptive only. Keep same-build pairs with both posts inside the intended second."""
    paired = dict(groups())
    for host in HOSTS:
        samples = paired[host + "-now"]
        later = paired[host + "-later"]
        kept = [i for i, row in samples.items() if row["marker_to_post"] < 1000000
                and 1000000 <= later[i]["marker_to_post"] < 2000000]
        for key in ("dispatch", "dispatch_to_first", "first"):
            changes = [later[i][key] - samples[i][key] for i in kept]
            yield [host, key, len(kept), median(changes) if changes else None,
                   sum(v < 0 for v in changes), " ".join(map(str, kept))]


def trials():
    """Replay the earlier and current traces separately in their original order."""
    hashes = verify()
    prior = memory["records"]("launch.jsonl")
    memory["validate"](prior, memory["blocks"](range(8)))
    main = records(FILES[1]) + records(FILES[2])
    validate(main, range(8), hashes)
    metrics = ("marker_to_post", "dispatch", "shell_settle", "dispatch_to_first",
               "first", "exact", "post_to_ready", "ready_to_dispatch")
    yield ["study", "block", "arm", "delay_ms", *metrics]
    for study, rows in (("launch-memory", prior), ("startup-dispatch", main)):
        for row in rows:
            delay = row.get("delay_ms", 0)
            result = intervals(dict(row, delay_ms=delay))
            yield [study, row["block"], row["arm"], delay, *[result.get(k) for k in metrics]]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    choice = parser.add_mutually_exclusive_group()
    choice.add_argument("--sensitivity", action="store_true", help="restrict by marker-to-post delay")
    choice.add_argument("--trials", action="store_true", help="include previous study for comparison")
    writer = csv.writer(sys.stdout, lineterminator="\n")
    args = parser.parse_args()
    if args.sensitivity:
        writer.writerow(["arm", "metric", "n", "median", "negative", "blocks"])
        writer.writerows(sensitivity())
    elif args.trials:
        writer.writerows(trials())
    else:
        writer.writerow(["condition", "metric", "n", "min", "median", "max", "negative"])
        writer.writerows(campaign())
