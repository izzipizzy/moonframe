"""Rebuild process-paired estimates after validating inputs and same-sample tags."""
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
from prepare import HERE, RAW, BINS, generate, sha
from metal import COVERAGE, HEADER, link
from timeline import CALIBRATION

BATCHES = {"control8": [0], "pilot8": [0], "control": [0], "pilot": [0], "first": [1, 2, 3, 4], "second": [5, 6, 7, 8]}
METRICS = ("post_view", "view", "read", "combined", "read_commit", "post_commit",
           "commit_marker", "commit_callback", "read_marker", "total", "hook", "call")
DELTA = ("host launch a_draw b_draw selected order target_ns post_view_us view_us read_us "
         "combined_us switch_us post_end_us read_commit_us post_commit_us commit_marker_us total_us")
FIELDS = "baseline_us candidate_us saved_us reduction_pct ab_pct ba_pct"


def table(columns, rows):
    out = io.StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(columns.split())
    for row in rows:
        assert len(row) == len(columns.split())
        writer.writerow(row)
    return out.getvalue()


def manifest(text):
    result = {}
    for line in text.splitlines():
        digest, name = line.split("  ")
        assert re.fullmatch("[a-f0-9]{64}", digest) and name not in result
        result[name] = digest
    return result


def batches(directory):
    original = any(directory.glob("*8.jsonl")) or (directory/"sources8.json.gz").exists()
    return [name for name in BATCHES if original or not name.endswith("8")]


def verify_sources(directory, suffix=""):
    if not suffix and "pilot8" in batches(directory):
        verify_sources(directory, "8")
    sources = json.loads(gzip.decompress((directory/f"sources{suffix}.json.gz").read_bytes()))
    old = manifest(sources["payload.sha256"])
    new = manifest((directory/f"payload{suffix}.sha256").read_text())
    expected = generate(sources, wide=not suffix)
    assert set(new) == set(old) | {"Submit.m"}
    for name, digest in new.items():
        if name in BINS:
            assert digest == old[name]
        elif name in expected:
            assert sources["staged/"+name] == expected[name]
            assert digest == sha(expected[name].encode())
        else:
            assert digest == old[name] == sha(sources["payload/"+name].encode())
    for key in ("run.py", "marker.swift"):
        assert old[key] == sha(sources["payload/"+key].encode())
    assert sources["timeline.py"] == (HERE/"timeline.py").read_text()
    assert "mach_absolute_time()" in sources["clock/crates/moonframe-core/src/module.rs"]
    assert "mach_wait_until" in expected["run.py"]
    if (directory/f"deploy{suffix}.log").exists():
        def log(name):
            return (directory/(name+".log")).read_text()

        assert log("payload"+suffix).splitlines()[0].split()[-1] in log("deploy"+suffix)
        for name in ("deploy"+suffix, "finish"):
            assert all(key+": OK" in log(name) for key in new)
        assert all(item in log("finish") for item in ("restored", "suspended", "released",
                   "marker: OK", "session: OK", "Submit.dylib: OK"))
        for batch in batches(directory):
            assert sha((directory/(batch+".jsonl")).read_bytes()) in log(batch)


def records(directory, batch):
    rows = list(map(json.loads, (directory/(batch+".jsonl")).read_text().splitlines()))
    expected = []
    for launch in BATCHES[batch]:
        for host in BINS[::1 if launch % 2 else -1]:
            plan = "ABBABAAB" if host == "gpui" else "BAABABBA"
            expected.append((host, launch, plan[(launch-1) % 8]))
    assert [(r["host"], r["launch"], r["first"]) for r in rows] == expected
    return rows


def intervals(event, rows):
    # Count all observed output commits strictly before the tagged one.
    ticks = [t for kind, _, t, _, _ in event["metal"] if kind == "commit"]
    for i, row in enumerate(rows[1:], 1):
        post = event["clicks"][i-1][0][2]
        end = event["all"][i+1][11]
        seq = row[21]
        if not row[23]:
            yield [*row[:6], seq, "", ""]
            continue
        tick, = [t for k, n, t, _, _ in event["metal"] if k=="commit" and n==seq]
        yield [*row[:6], seq, sum(post <= t < end for t in ticks), sum(end <= t < tick for t in ticks)]


def matched(rows):
    counts = Counter()
    for start in range(4, len(rows), 4):
        for j in (start, start+1):
            first, second = rows[j], rows[j+2]
            order = first[3]+second[3]
            assert first[4] == second[4] and order in ("AB", "BA") and first[20] == second[20]
            counts[first[4], order] += 1
            a, b = (first, second) if order == "AB" else (second, first)
            yield [*a[:2], a[2], b[2], a[4], order, a[20]], a, b
    assert counts == {(selected, order): 3 for selected in (1, 2) for order in ("AB", "BA")}


def difference(a, b):
    def diff(key):
        idx = HEADER.split().index(key+"_us")
        return a[idx]-b[idx]

    pre, view, read, combined, gap, tail, post, marker, total = map(diff, (
        "post_view", "view", "read", "combined", "switch", "read_commit",
        "post_commit", "commit_marker", "total"))
    end = pre+combined+gap
    assert math.isclose(combined, view+read, abs_tol=1e-7)
    assert math.isclose(post, end+tail, abs_tol=1e-7)
    assert math.isclose(total, post+marker, abs_tol=1e-7)
    return [pre, view, read, combined, gap, end, tail, post, marker, total]


def halves(values):
    x = sorted(values)
    n = len(x)
    if n < 2:
        return [n, *([x[0]]*5 if n else [""]*5)]
    k = n//2
    return [n, median(x), median(x[:k]), median(x[-k:]), min(x), max(x)]


def regenerate(directory):
    verify_sources(directory)
    draws, clocks, counts, pairs, launches, deltas, summary = [], [], [], [], [], [], []
    intervening = []
    seen = set()
    for batch in batches(directory):
        for event in records(directory, batch):
            assert event["pid"] not in seen
            seen.add(event["pid"])
            rows, bounds, coverage = link(batch, event)
            counts.append(coverage)
            if batch not in ("first", "second"):
                continue
            intervening.extend(intervals(event, rows))
            draws.extend(rows)
            clocks.extend(bounds)
            completed = [(key,a,b) for key,a,b in matched(rows) if a[23] != "" and b[23] != ""]
            deltas.extend([*key, *difference(a,b)] for key,a,b in completed)
            for metric in METRICS:
                col = HEADER.split().index(metric+"_us")
                group = []
                for key, a, b in completed:
                    x, y = a[col], b[col]
                    group.append([*key, metric, x, y, x-y, 100*(1-y/x) if x else ""])
                pairs.extend(group)

                def mid(index, order=None):
                    data = [p[index] for p in group if p[index] != "" and (not order or p[5] == order)]
                    return median(data) if data else ""

                launches.append([event["host"], event["launch"], event["first"], metric,
                                 *(mid(i) for i in range(8,12)), mid(11,"AB"), mid(11,"BA"), len(group)])
    for host in BINS:
        assert Counter((s[2], s[3]) for s in draws if s[0]==host) == {
            (draw, arm): 4 for draw in range(28) for arm in "AB"}
        for metric in METRICS:
            group = [s for s in launches if s[0]==host and s[3]==metric]
            for col, name in enumerate(FIELDS.split(), 4):
                xx = [s[col] for s in group if s[col] != ""]
                wins = sum(v > 0 for v in xx) if col >= 6 else ""
                summary.append([host,metric,name,*halves(xx),wins])
    return {
        "intervening.csv": table("host launch draw arm selected phase sequence post_to_end end_to_tag", intervening),
        "samples.csv": table(HEADER, draws),
        "calibration.csv": table(CALIBRATION, clocks),
        "coverage.csv": table(COVERAGE, counts),
        "pairs.csv": table("host launch a_draw b_draw selected order target_ns metric baseline_us "
                           "candidate_us saved_us reduction_pct", pairs),
        "deltas.csv": table(DELTA, deltas),
        "launches.csv": table("host launch first metric "+FIELDS+" pairs", launches),
        "summary.csv": table("host metric field n median q1 q3 min max positive", summary),
    }


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--directory", type=Path, default=RAW)
    p.add_argument("--batch", choices=BATCHES)
    p.add_argument("--write", action="store_true")
    p.add_argument("--inputs", action="store_true")
    args = p.parse_args()
    if not __debug__:
        raise SystemExit("enable assertions")
    if args.inputs:
        verify_sources(args.directory)
        print("verified staged sources and manifest")
    elif args.batch:
        print(COVERAGE)
        for row in records(args.directory, args.batch):
            print(*link(args.batch, row)[2])
    else:
        for name, text in regenerate(args.directory).items():
            path = args.directory/name
            if args.write:
                with path.open("x") as out:
                    out.write(text)
            else:
                assert path.read_text() == text
            print(name, len(text.splitlines())-1, "rows")
