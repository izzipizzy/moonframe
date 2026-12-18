"""Rebuild all tables from one recorded release binary and archived source inputs."""
import argparse
from collections import Counter
import csv
import gzip
import io
import json
import math
from pathlib import Path
import re
from statistics import median
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from inject import changes, INPUTS
from record import PILOT, PLANS, sha
from stage import FIELDS, HERE, RAW

INDEX = "process draw phase order selected nodes view_us"


def load(directory):
    def launches(file):
        header, *runs = map(json.loads, (directory / file).read_text().splitlines())
        return header, runs
    header, events = launches("runs.jsonl")
    pilot_header, pilots = launches("pilot.jsonl")
    assert header == pilot_header
    inputs = json.loads(gzip.decompress((directory / "sources.json.gz").read_bytes()))
    return header, inputs, pilots, events


def verify_sources(header, inputs):
    assert re.fullmatch("[0-9a-f]{64}", header["binary"])
    assert header["inputs"] == {k: sha(v.encode()) for k, v in inputs.items()}
    assert inputs["paired.rs"] == (HERE / "paired.rs").read_text()
    assert set(inputs) >= set(INPUTS)
    assert "in table.pairs::<Value, Value>()" in inputs["baseline/" + FIELDS]
    assert "table.for_each::<Value, Value>" in inputs["candidate/" + FIELDS]
    generated = {"prepared/" + path: body for path, body in changes(inputs).items()}
    assert generated == {k: v for k, v in inputs.items() if k.startswith("prepared/")}


def verify_run(raw, number, plan, count):
    assert (raw["process"], raw["plan"], raw["count"], raw["code"]) == (number, plan, count, 0)
    for key in ("load", "end_load"):
        assert len(raw[key]) == 3 and all(math.isfinite(x) and x >= 0 for x in raw[key])
    *lines, tail = raw["output"].splitlines()
    assert tail == f"verified {plan} {count} release"
    assert len(lines) == count
    result = []
    timed = 0
    for index, line in enumerate(lines):
        tag, draw, order, selected, nodes, rows, view, first, second, verdict = line.split()
        assert (tag, verdict) == ("pair", "equal")
        assert int(draw) == index and int(selected) == 1 + index % 2
        assert int(nodes) == 1397 and int(rows) == 96
        assert order == (plan[::-1] if index % 4 in (1, 2) else plan)
        view, first, second = map(int, (view, first, second))
        assert min(view, first, second) > 0
        timed += view + first + second
        phase = "cold" if index == 0 else "settle" if index < 3 else "warm"
        row = [number, index, phase, order, int(selected), int(nodes), view/1000]
        if plan[0] == plan[1]:
            row.extend((first/1000, second/1000, 100*(1-second/first)))
        else:
            a, b = (first, second) if order == "AB" else (second, first)
            row.extend((a/1000, b/1000, 100*(1-b/a), first/1000, second/1000))
        result.append(row)
    assert raw["elapsed_ns"] >= timed
    warm = result[3:]
    if plan[0] != plan[1]:
        assert set(Counter((s[3], s[4]) for s in warm).values()) == {len(warm)//4}
    return result


def table(columns, rows):
    out = io.StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(columns.split())
    writer.writerows(rows)
    return out.getvalue()


def describe(label, metric, values):
    x = sorted(values)
    n = len(x)
    assert n >= 4 and n % 2 == 0
    wins = sum(v > 0 for v in x) if metric.endswith("_pct") else ""
    return [label, metric, n, median(x), median(x[:n//2]), median(x[n//2:]), min(x), max(x), wins]


def regenerate(header, inputs, pilots, events):
    verify_sources(header, inputs)
    for n, (event, plan) in enumerate(zip(pilots, PILOT, strict=True), 1):
        verify_run(event, n, plan, 7)
    samples, controls, primary, duplicates, launches, summary = [], [], [], [], [], []
    for n, (event, plan) in enumerate(zip(events, PLANS, strict=True), 1):
        data = verify_run(event, n, plan, 35)
        launches.append([n, plan, event["elapsed_ns"]/1e6, *event["load"], *event["end_load"]])
        warm = data[3:]

        def mid(column, order=None):
            return median(x[column] for x in warm if order is None or x[3] == order)

        if plan[0] != plan[1]:
            samples.extend(data)
            ab, ba = mid(9, "AB"), mid(9, "BA")
            # Balanced multiplicative effect if reading second scales both methods equally.
            balanced = 100*(1-math.sqrt((1-ab/100)*(1-ba/100)))
            primary.append([n, plan, mid(7), mid(8), mid(9), ab, ba, balanced])
        else:
            controls.extend(data)
            duplicates.append([n, plan, mid(7), mid(8), mid(9)])
    for i, name in enumerate(["baseline_us", "candidate_us", "reduction_pct", "ab_pct", "ba_pct",
                              "balanced_pct"], 2):
        summary.append(describe("warm", name, [s[i] for s in primary]))
    for order in ("AB", "BA", "AA", "BB"):
        repeat = order[0] == order[1]
        cold = [s for s in (controls if repeat else samples) if s[1] == 0 and s[3] == order]
        for i, label in enumerate(["first_us", "second_us"], 7 if repeat else 10):
            summary.append(describe("cold_" + order, label, [s[i] for s in cold]))
        metric = "second_reduction_pct" if repeat else "reduction_pct"
        summary.append(describe("cold_" + order, metric, [s[9] for s in cold]))
        if repeat:
            summary.append(describe("warm_" + order, metric,
                                    [s[4] for s in duplicates if s[1] == order]))
    return {
        "samples.csv": table(INDEX + " baseline_us candidate_us reduction_pct first_us second_us", samples),
        "controls.csv": table(INDEX + " first_us second_us second_reduction_pct", controls),
        "processes.csv": table("process cold_order baseline_us candidate_us reduction_pct ab_pct ba_pct balanced_pct", primary),
        "control_processes.csv": table("process order first_us second_us second_reduction_pct", duplicates),
        "launches.csv": table("process cold_order elapsed_ms start_1m start_5m start_15m end_1m end_5m end_15m", launches),
        "summary.csv": table("group metric n median q1 q3 min max positive", summary),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--directory", type=Path, default=RAW)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("enable assertions")
    record = load(args.directory)
    if not args.write:
        from refusals import verify
        evidence = (args.directory / "refusals.jsonl").read_text().splitlines()
        verify(*record[:2], map(json.loads, evidence))
    log = args.directory / "paired-release.log"
    if log.exists():
        assert record[0]["binary"] in log.read_text()
    for name, contents in regenerate(*record).items():
        path = args.directory / name
        if args.write:
            with path.open("x") as out:
                out.write(contents)
        else:
            assert path.read_text() == contents
        print(name, len(contents.splitlines())-1, "rows")
