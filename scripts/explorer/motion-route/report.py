"""Replay per-element motion trials using original sample IDs and callback clocks."""
import csv
import hashlib
import json
from pathlib import Path
import runpy
import sys

HERE = Path(__file__).resolve().parent
KIT = HERE.parent
RAW = KIT / "raw/motion-route"
driver = runpy.run_path(str(HERE / "motion.py"))
frames = runpy.run_path(str(KIT / "frame-delivery/report.py"))
pixels = runpy.run_path(str(KIT / "presentation/pixel_report.py"))
require = frames["require"]
BLOCKS = range(8)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def verify():
    baseline = frames["manifest"](KIT / "raw/frame-delivery/guest.sha256")
    current = frames["manifest"](RAW / "guest.sha256")
    for name, digest in baseline.items():
        if name not in ("Receipt.dylib", "pixel", "pilot.jsonl", "quiet.jsonl"):
            require(current[name] == digest, "different original input " + name)
    source = (KIT / "startup-phases/click.luau").read_bytes()
    require(sha(source) == current["control.luau"] == current["app/main.luau"], "control")
    require(sha((HERE / "motion.py").read_bytes()) == current["motion.py"], "motion script")
    for name in ("pilot.jsonl", "paired.jsonl", "toolbox.sha256"):
        require(sha((RAW / name).read_bytes()) == current[name], "guest output " + name)
    host = frames["manifest"](RAW / "host.sha256")
    require(set(host) == {"../../frame-delivery/load.py", "pilot-load.jsonl", "paired-load.jsonl"},
            "host provenance")
    for relative, digest in host.items():
        require(sha((RAW / relative).read_bytes()) == digest, "host output " + relative)
    return current


def records(name):
    return [json.loads(line) for line in (RAW / (name + ".jsonl")).read_text().splitlines()]


def timing(row):
    data = frames["intervals"](row)
    crossing = pixels["crossing"](row, True)
    times = {f[0] - row["post"]: i for i, f in enumerate(row["frames"]) if i}
    first = times[crossing["first"]]
    threshold = times[crossing["threshold"]]
    exact = times[data["exact"]]
    require(first <= threshold <= exact and row["frames"][first][7] == 85, "partial or reversed")
    require(row["frames"][exact][1:7] == pixels["GREEN"], "missing green")
    samples = row["samples"]
    require(all(samples[i][7] <= samples[i+1][7] for i in range(first, exact)), "sample order")
    result = dict(dispatch=data["dispatch"], first_callback=data["first_callback"],
                  threshold_callback=samples[threshold][7] - row["post"],
                  exact_callback=samples[exact][7] - row["post"],
                  first_display=data["first"], threshold_display=crossing["threshold"],
                  exact_display=data["exact"], first_to_exact=samples[exact][7] - samples[first][7])
    return result, (first, threshold, exact)


def trials(rows, blocks, manifest):
    expected = [(i, host, mode) for i in blocks for host, mode in driver["order"](i)]
    require(len(rows) == len(expected) == len({r["pid"] for r in rows}), "missing or duplicate PID")
    control = (KIT / "startup-phases/click.luau").read_bytes()
    previous = 0
    for row, (block, host, mode) in zip(rows, expected):
        arm = host + "-parallel"
        require((row["block"], row["host"], row["style"]) == (block, arm, mode), "trial order")
        require(row["arm"] == arm and row["sha256"] == manifest[arm], "binary")
        require(row["fixture"] == sha(driver["fixture"](control, mode)), "style")
        require(not row["hook"] and not row["delay_ms"] and not row["receipts"], "intervention")
        require("failure" not in row and row["start"][0] > previous, "failed or overlapping trial")
        previous = row["end"][2]
        result, indices = timing(row)
        yield block, host, mode, row, result, indices


def paired():
    hashes = verify()
    for name in ("pilot", "paired"):
        frames["load_window"](records(name + "-load"))
    list(trials(records("pilot"), [-1], hashes))
    return list(trials(records("paired"), BLOCKS, hashes))


def groups():
    series = {}
    for block, host, mode, _, result, _ in paired():
        series.setdefault(f"{host}-{mode}", {})[block] = result
    yield from series.items()
    for x, y in (("gpui-none", "gpui-default"), ("rune-none", "rune-default"),
                 ("rune-none", "gpui-none"), ("rune-default", "gpui-default")):
        yield x + "-minus-" + y, {
            b: {key: value - series[y][b][key] for key, value in series[x][b].items()}
            for b in BLOCKS
        }


def rows():
    for block, host, mode, row, data, indices in paired():
        ids = [row["samples"][i][0] for i in indices]
        first, _, exact = indices
        yield dict(block=block, host=host, style=mode, pid=row["pid"],
                   first_id=ids[0], threshold_id=ids[1], exact_id=ids[2],
                   intermediate_samples=exact-first, **data)


if __name__ == "__main__":
    trials_csv = list(rows())
    out = csv.DictWriter(sys.stdout, fieldnames=list(trials_csv[0]), lineterminator="\n")
    out.writeheader()
    out.writerows(trials_csv)
