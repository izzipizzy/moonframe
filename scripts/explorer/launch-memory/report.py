"""Replay the guest launches. Durations in us, RSS and footprint in bytes."""
import csv
import hashlib
import json
from pathlib import Path
import runpy
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
RAW = HERE.parent / "raw/launch-memory"
startup = runpy.run_path(str(HERE.parent / "startup-phases/report.py"))
clicks = runpy.run_path(str(HERE.parent / "first-click/report.py"))
require = startup["require"]
ARMS = ("gpui", "gpui-parallel", "rune", "defer", "rune-parallel")
PAIRS = (
    ("gpui-parallel", "gpui"),
    ("rune-parallel", "rune"),
    ("rune-parallel", "defer"),
    ("defer", "rune"),
)


def measurements(row):
    arm = row["arm"]
    renderer = arm.split("-")[0]
    current = dict(row, arm=renderer)
    click = clicks["timing"](current)
    require(click["first_count"] == 85 and click["first"] == click["broad"], "partial first change")
    require(click["exact"] is not None, "did not reach exact green")
    phase = startup["phases"](dict(current, click=True, response=[
        row["post"], row["post"] + click["threshold"]]))
    pid, status, peak, user, system = row["exit"]
    require(pid == row["pid"] and status == -15, "unexpected termination")
    require(peak > 0 and user >= 0 and system >= 0, "missing wait4 counters")
    before = row["rss"]
    require(before, "no pre-marker RSS")
    snapshots = before + [row["marker_memory"], row["final_memory"]]
    previous = row["spawned"][0]
    for a, b, rss, footprint in snapshots:
        require(previous <= a <= b <= row["end"][2], "sample times")
        require(0 <= rss <= peak and footprint >= 0, "RSS outside process high-water mark")
        previous = b
    require(before[-1][1] <= row["callback"][0] <= row["marker_memory"][0]
            and row["marker_memory"][1] <= row["post"] < row["final_memory"][0],
            "snapshot order")
    # Sampled to the marker's display timestamp, independent of callback delivery.
    early = [r for r in before if r[1] <= row["marker"][0]]
    require(early, "no launch samples")
    return dict(
        catalogue=phase["sources_to_catalogue"], workspace=phase["workspace"],
        demo_load=phase["scopes_to_scopes_demos"], settle=phase["mods_instances_to_settle_report"],
        prebuild=phase["prebuild"], marker=phase["marker"], first=click["first"],
        dispatch=click["dispatch"], green=click["threshold"], exact=click["exact"],
        launch_to_first=click["launch_to_first"], peak_rss=peak,
        sampled_launch_peak=max(r[2] for r in early),
        marker_rss=row["marker_memory"][2], final_rss=row["final_memory"][2],
        marker_footprint=row["marker_memory"][3], final_footprint=row["final_memory"][3],
        launch_samples=len(early), user_us=round(user * 1e6), system_us=round(system * 1e6),
        drift=click["drift"], bracket=click["bracket"],
    )


def validate(rows, order):
    expected = [(block, arm) for block, arms in order for arm in arms]
    require([(r["block"], r["arm"]) for r in rows] == expected, "unexpected order")
    require(len({r["pid"] for r in rows}) == len(rows), "duplicate PID")
    hashes = {p: digest for digest, p in
              (line.split() for line in (RAW / "host.sha256").read_text().splitlines())}
    previous = 0
    data = {arm: {} for arm in ARMS}
    for row in rows:
        arm = row["arm"]
        host = "rune" if arm == "defer" else arm
        require(row["host"] == host and row["sha256"] == hashes[host], "build changed")
        require(row["start"][0] > previous and "failure" not in row, "incomplete launch")
        previous = row["end"][2]
        data[arm][row["block"]] = measurements(row)
    return data


def distributions(data):
    for new, old in PAIRS:
        require(data[new].keys() == data[old].keys(), "incomplete pair")
        data[new + "-minus-" + old] = {
            b: {k: v - data[old][b][k] for k, v in record.items()}
            for b, record in data[new].items()
        }
    for arm, blocks in data.items():
        for metric in next(iter(blocks.values())):
            values = [r[metric] for r in blocks.values()]
            yield [arm, metric, len(values), min(values), median(values), max(values),
                   sum(x < 0 for x in values)]


def records(name):
    return [json.loads(line) for line in (RAW / name).read_text().splitlines()]


def blocks(indices):
    for i in indices:
        gpui, rune = list(ARMS[:2]), list(ARMS[2:])
        if i % 2:
            gpui.reverse()
            rune.reverse()
        yield i, gpui + rune if i % 4 in (0, 3) else rune + gpui


def campaign():
    hashes = (RAW / "host.sha256").read_text()
    require((RAW / "guest.sha256").read_text().startswith(hashes), "guest checksums")
    require(hashlib.sha256((HERE / "run.py").read_bytes()).hexdigest() in hashes, "driver drift")
    validate(records("pilot.jsonl"), blocks([-1]))
    rows = records("launch.jsonl")
    yield from distributions(validate(rows, blocks(range(8))))


if __name__ == "__main__":
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["condition", "metric", "n", "min", "median", "max", "negative"])
    writer.writerows(campaign())
