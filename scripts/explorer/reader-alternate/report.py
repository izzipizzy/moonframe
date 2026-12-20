"""Verify paired single traversals, receipts and order before rebuilding statistics."""
import argparse
from collections import Counter
import csv
import gzip
from hashlib import sha256
import io
import json
import math
from pathlib import Path
import re
from statistics import median
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from package import APP, BINS, RAW, FIELDS, MODULE, DRIVER, HERE, probe, SCRIPT
from run import HOSTS, CLICKS, schedule

BATCHES = {"pilot": [0], "first": [1, 2, 3, 4], "second": [5, 6, 7, 8]}
METRICS = ("view", "read", "combined")
FIELDS_OUT = "baseline_us candidate_us saved_us reduction_pct ab_pct ba_pct"


def table(columns, rows):
    out = io.StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(columns.split())
    writer.writerows(rows)
    return out.getvalue()


def verify_sources(directory):
    files = json.loads(gzip.decompress((directory / "sources.json.gz").read_bytes()))
    manifest = {}
    for row in (directory / "payload.sha256").read_text().splitlines():
        digest, name = row.split("  ")
        assert name not in manifest and re.fullmatch("[a-f0-9]{64}", digest)
        manifest[name] = digest
    assert set(manifest) == {*BINS, *APP, *SCRIPT, "app/main.luau", "app/mods/inbox/main.luau", "marker.swift"}
    assert len({manifest[name] for name in BINS}) == len(BINS)
    assert manifest["marker.swift"] == "63523a0168e6579fe6504c622d398dac5ebfbc90fa329a8b3f373766bd998a68"
    for name, digest in manifest.items():
        if name not in BINS:
            assert sha256(files["payload/" + name].encode()).hexdigest() == digest
    assert files["payload/run.py"] == (HERE / "run.py").read_text()
    assert files["clock/" + MODULE] == probe(files[MODULE])
    assert files["clock/" + MODULE].count("let read = node::read_view(") == 1
    assert '.app_dir(std::path::PathBuf::from("app"))' in files["clock/" + DRIVER]
    prepared = files["prepared/" + FIELDS]
    for name, method, expr in [("baseline", "prior", "table.pairs::<Value, Value>()"),
                               ("candidate", "current", "table.for_each::<Value, Value>")]:
        text = files[name + "/" + FIELDS]
        body = text[text.index("    fn table("):text.index("    /// Where the element was built")]
        assert expr in body and body.replace("fn table(", f"fn {method}(", 1) in prepared
    if (directory / "pilot-top.jsonl").exists():
        from lower import lower
        patched = lower(files["payload/marker.swift"])
        digest = sha256(patched.encode()).hexdigest()
        assert digest == "b102f1d0afaa0aa9d5f5f27d3a1dc203a5fe5eeca4d39dacd7b1601e5ad2f10f"
        failed = json.loads((directory / "pilot-top.jsonl").read_text())
        assert failed["failure"] == "TimeoutError" and failed["where"] == "timeout click"
        assert failed["point"] == [640, 28] and failed["host"] == "rune"
        assert not failed["clicks"] and failed["all"] == failed["initial"]
        assert failed["initial"][1][:2] == [1397, 0] and failed["initial"][1][-2:] == [96, 1]
        if (directory / "lower.log").exists():
            assert digest in (directory / "lower.log").read_text()
            attempt = sha256((directory / "pilot-top.jsonl").read_bytes()).hexdigest()
            assert attempt in (directory / "pilot-top.log").read_text()
    if (directory / "deploy.log").exists():
        for log in ("deploy", "finish"):
            receipt = (directory / (log + ".log")).read_text()
            assert all(name + ": OK" in receipt for name in manifest)
        assert all(word in receipt for word in ("restored", "suspended", "released"))
        for host in HOSTS:
            assert manifest[host] in (directory / (host + ".log")).read_text()
        for batch in BATCHES:
            log = (directory / (batch + ".log")).read_text()
            assert sha256((directory / (batch + ".jsonl")).read_bytes()).hexdigest() in log
    return manifest


def records(directory, name):
    events = [json.loads(line) for line in (directory / (name + ".jsonl")).read_text().splitlines()]
    for event, key in zip(events, schedule(BATCHES[name]), strict=True):
        assert tuple(event[k] for k in ("host", "first", "launch")) == key
    return events


def desktop(event):
    assert event["complete"] and "failure" not in event and event["exit_before_stop"] is None
    assert len(event["load"]) == 3 and all(math.isfinite(x) and x >= 0 for x in event["load"])
    x, y = event["point"]
    assert x == 640 and 0 < y < 720
    visible = event["visible"]
    assert visible > event["start"] > 0
    assert len(event["clicks"]) == CLICKS
    shell, cold = event["initial"]
    assert shell[:2] == [1, 0] and shell[4:] == [0, int(event["first"] == "A"), 0, 0]
    assert min(shell[2:4]) > 0
    traces = [shell, cold]
    moments = [("", visible)]
    for post, display, logs in event["clicks"]:
        assert visible < post < display
        visible = display
        item, = logs
        traces.append(item)
        moments.append((post, display))
    assert traces == event["all"]
    return traces, moments


def samples(event):
    traces, moments = desktop(event)
    cycle = "ABBABAAB" if event["first"] == "A" else "BAABABBA"
    rows = []
    for draw, (log, receipt) in enumerate(zip(traces[1:], moments, strict=True)):
        nodes, problems, view, read, index, prior, count, selected = log
        assert all(type(v) is int for v in log)
        assert nodes == 1397 and problems == 0 and min(view, read) > 0
        assert count == 96 and selected == 1 + draw % 2 and index == draw
        arm = cycle[draw % 8]
        assert prior == int(arm == "A")
        phase = "cold" if draw == 0 else "settle" if draw < 4 else "warm"
        rows.append([event["host"], event["launch"], draw, arm, selected, view/1000,
                     read/1000, (view+read)/1000, phase, event["first"], *receipt])
    assert Counter((r[3], r[4]) for r in rows[4:]) == {
        (arm, selected): 6 for arm in "AB" for selected in (1, 2)}
    return rows


def matched(rows, metric):
    column = METRICS.index(metric) + 5
    pairs = []
    for start in range(4, len(rows), 4):
        for j in (start, start+1):
            first, second = rows[j], rows[j+2]
            order = first[3] + second[3]
            assert first[4] == second[4] and order in ("AB", "BA")
            a, b = (first, second) if order == "AB" else (second, first)
            baseline, candidate = a[column], b[column]
            pairs.append([*first[:2], metric, a[2], b[2], first[4], order, baseline,
                          candidate, baseline-candidate, 100*(1-candidate/baseline)])
    assert Counter((s[5], s[6]) for s in pairs) == {
        (selected, order): 3 for selected in (1, 2) for order in ("AB", "BA")}
    return pairs


def stats(values):
    x = sorted(values)
    assert len(x) == 8
    return [len(x), median(x), median(x[:4]), median(x[4:]), min(x), max(x)]


def regenerate(directory):
    verify_sources(directory)
    draws, pairs, launches, summary = [], [], [], []
    for batch in BATCHES:
        for event in records(directory, batch):
            rows = samples(event)
            if batch == "pilot":
                continue
            draws.extend(rows)
            for metric in METRICS:
                group = matched(rows, metric)
                pairs.extend(group)
                launches.append([event["host"], event["launch"], event["first"], metric,
                                 *(median(s[i] for s in group) for i in range(7, 11)),
                                 *(median(s[-1] for s in group if s[6] == order)
                                   for order in ("AB", "BA"))])
    for host in HOSTS:
        assert Counter((s[2], s[3]) for s in draws if s[0] == host) == {
            (draw, arm): 4 for draw in range(CLICKS + 1) for arm in "AB"}
        for metric in METRICS:
            group = [s for s in launches if s[0] == host and s[3] == metric]
            for col, field in enumerate(FIELDS_OUT.split(), 4):
                values = [s[col] for s in group]
                positive = sum(v > 0 for v in values) if col >= 6 else ""
                summary.append([host, metric, field, *stats(values), positive])
    return {
        "samples.csv": table("host launch draw arm selected view_us read_us combined_us phase first post_us display_us", draws),
        "pairs.csv": table("host launch metric a_draw b_draw selected order baseline_us candidate_us saved_us reduction_pct", pairs),
        "launches.csv": table("host launch first metric " + FIELDS_OUT, launches),
        "summary.csv": table("host metric field n median q1 q3 min max positive", summary),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--directory", type=Path, default=RAW)
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--batch", choices=BATCHES)
    parser.add_argument("--inputs", action="store_true")
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("enable assertions")
    if args.inputs:
        print("verified inputs", len(verify_sources(args.directory)))
    elif args.batch:
        for row in records(args.directory, args.batch):
            print(row["host"], row["launch"], len(samples(row)), "verified")
    else:
        for name, text in regenerate(args.directory).items():
            path = args.directory / name
            if args.write:
                with path.open("x") as out:
                    out.write(text)
            else:
                assert path.read_text() == text
            print(name, len(text.splitlines())-1, "rows")
