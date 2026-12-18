"""Replay sibling fills from the same locked buffer. Times in microseconds."""
import csv
import json
from pathlib import Path
import runpy
import sys

HERE = Path(__file__).resolve().parent
KIT = HERE.parent
RAW = KIT / "raw/sibling-motion"
driver = runpy.run_path(str(HERE / "run_rows.py"))
motion = runpy.run_path(str(KIT / "motion-route/report.py"))
frames = motion["frames"]
require, sha, manifest = motion["require"], motion["sha"], frames["manifest"]
BLOCKS = range(6)


def records(name):
    return [json.loads(line) for line in (RAW / (name + ".jsonl")).read_text().splitlines()]


def verify():
    hashes = manifest(RAW / "guest.sha256")
    prior = manifest(KIT / "raw/motion-route/guest.sha256")
    for name in ("gpui-parallel", "rune-parallel", "toolbox.sha256", "run.py", "frames.py",
                 "run_native.py", "measure.py", "trace.swift", "first.swift", "delivery.py", "dispatch.py"):
        require(hashes[name] == prior[name], "different stage: " + name)
    require(sha((HERE / "run_rows.py").read_bytes()) == hashes["run_rows.py"], "driver")
    require(sha((HERE / "main.luau").read_bytes()) == hashes["template.luau"] == hashes["app/main.luau"],
            "different template")
    host = manifest(RAW / "host.sha256")
    require(set(host) == {"../../frame-delivery/load.py", "pilot-load.jsonl", "paired-load.jsonl"},
            "missing load files")
    for name, digest in host.items():
        require(sha((RAW / name).read_bytes()) == digest, name)
    for batch in ("pilot", "paired"):
        name = batch + ".jsonl"
        require(sha((RAW / name).read_bytes()) == hashes[name], name)
        frames["load_window"](records(batch + "-load"))
    return hashes


def cells(record):
    """One reference, one sample timeline, three independent RGB series."""
    require(len(record["samples"]) == len(record["rows"]) > 1, "buffer count")
    for i, sample in enumerate(record["rows"]):
        require(len(sample) == 27 and sample[0] == sample[9] == sample[18], "buffer identity")
        if i == 0:
            require(all(sample[j:j+2] == [0, 0] for j in (7, 16, 25)), "reference change")
    def series(index):
        start = index * 9
        grid = [sample[start:start+9] for sample in record["rows"]]
        grid[0] = grid[0][:7]
        return dict(record, frames=grid)

    # The instant row supplies the common input validation. A fade can change
    # all 85 points by fewer than four levels on its first changed sample.
    primary, _ = motion["timing"](series(record["policies"].index("instant")))
    for pos, style in enumerate(record["policies"]):
        row = series(pos)
        grid = row["frames"]
        marks = motion["pixels"]["crossing"](row, True)
        times = {f[0] - row["post"]: i for i, f in enumerate(grid) if i}
        first, broad, threshold = (times[marks[key]] for key in ("first", "broad", "threshold"))
        exact = 1 + max(i for i, f in enumerate(grid) if f[1:7] != motion["pixels"]["GREEN"])
        require(grid[first][7] == 85 and first <= broad <= threshold <= exact < len(grid),
                "incomplete or partial change")
        require(all(f[1:7:2] == f[2:7:2] for f in grid), "nonuniform patch")
        samples = row["samples"]
        callbacks = [samples[i][7] - row["post"] for i in (first, broad, threshold, exact)]
        require(primary["dispatch"] <= callbacks[0], "early change")
        timing = dict(dispatch=primary["dispatch"], first_callback=callbacks[0],
                      broad_callback=callbacks[1], threshold_callback=callbacks[2],
                      exact_callback=callbacks[3], first_to_exact=callbacks[3]-callbacks[0])
        yield pos, style, timing, (first, threshold, exact)


def trials(rows, blocks, hashes):
    order = [(b, h) for b in blocks for h in driver["hosts"](b)]
    require(len(rows) == len(order) == len({r["pid"] for r in rows}), "missing or duplicate PID")
    template = (HERE / "main.luau").read_bytes()
    previous = 0
    for row, (b, host) in zip(rows, order):
        arm = host + "-parallel"
        require(row["host"] == arm == row["arm"] and row["block"] == b, "trial order")
        require(tuple(row["policies"]) == driver["policies"](b), "wrong style order")
        require(row["sha256"] == hashes[arm], "binary")
        require(row["fixture"] == sha(driver["fixture"](template, b)), "fixture")
        require("failure" not in row and previous < row["start"][0], "overlap or failure")
        require(not row["hook"] and not row["receipts"] and row["delay_ms"] == 0, "intervention")
        previous = row["end"][2]
        for pos, style, timing, indices in cells(row):
            first, threshold, exact = indices
            samples = row["samples"]
            yield dict(block=b, host=host, pid=row["pid"], position=pos+1, style=style,
                       first_id=samples[first][0], threshold_id=samples[threshold][0],
                       exact_id=samples[exact][0], intermediate_samples=exact-first, **timing)


def paired():
    hashes = verify()
    list(trials(records("pilot"), [-1], hashes))
    return list(trials(records("paired"), BLOCKS, hashes))


def groups():
    series = {}
    for row in paired():
        timing = {k: row[k] for k in ("first_callback", "broad_callback", "threshold_callback", "exact_callback",
                                      "first_to_exact")}
        series.setdefault(row["host"] + "-" + row["style"], {})[row["block"]] = timing
    yield from series.items()
    for host in ("rune", "gpui"):
        a = series[host + "-instant"]
        for sibling in ("default", "fade"):
            other = series[host + "-" + sibling]
            yield f"{host}-instant-minus-{host}-{sibling}", {
                b: {name: value-other[b][name] for name, value in a[b].items()} for b in BLOCKS
            }


if __name__ == "__main__":
    data = paired()
    output = csv.DictWriter(sys.stdout, fieldnames=list(data[0]), lineterminator="\n")
    output.writeheader()
    output.writerows(data)
