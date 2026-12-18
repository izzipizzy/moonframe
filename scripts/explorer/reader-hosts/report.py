"""Verify every display receipt and checked draw before comparing launches."""
import argparse
import csv
import gzip
from hashlib import sha256
import io
import json
from pathlib import Path
import re
from statistics import median
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from package import APP, BINS, RAW, FIELDS, MODULE, DRIVER, HERE, probe, driver, SCRIPT
from run import ARMS, HOSTS, CLICKS, schedule

BATCHES = {"pilot": [0], "first": [1, 2, 3, 4], "second": [5, 6, 7, 8]}


def table(columns, rows):
    buffer = io.StringIO()
    writer = csv.writer(buffer, lineterminator="\n")
    writer.writerow(columns.split())
    writer.writerows(rows)
    return buffer.getvalue()


def verify_sources(directory):
    files = json.loads(gzip.decompress((directory / "sources.json.gz").read_bytes()))
    manifest = {}
    for row in (directory / "payload.sha256").read_text().splitlines():
        digest, name = row.split("  ")
        assert name not in manifest and re.fullmatch("[a-f0-9]{64}", digest)
        manifest[name] = digest
    assert set(manifest) == {*BINS, *APP, *SCRIPT, "app/main.luau", "app/mods/inbox/main.luau", "marker.swift"}
    assert len({manifest[name] for name in BINS}) == len(BINS)
    for name, digest in manifest.items():
        if name not in BINS:
            assert sha256(files["payload/" + name].encode()).hexdigest() == digest
    for name in SCRIPT:
        assert files["payload/" + name] == (HERE / name).read_text()
    assert files["payload/app/mods/inbox/main.luau"] == (HERE / "main.luau").read_text()
    assert files["clock/" + MODULE] == probe(files[MODULE])
    assert files["clock/" + DRIVER] == driver(files[DRIVER])
    assert "table.pairs::<Value, Value>()" in files["baseline/" + FIELDS]
    assert "table.for_each::<Value, Value>" in files["candidate/" + FIELDS]
    if (directory / "hosts-deploy.log").exists():
        receipt = (directory / "hosts-deploy.log").read_text()
        assert all(name + ": OK" in receipt for name in manifest)
        for binary in BINS:
            build = binary.replace("-baseline", "-base")
            log = (directory / ("hosts-" + build + ".log")).read_text()
            assert manifest[binary] in log
        for batch in BATCHES:
            log = (directory / ("hosts-" + batch + ".log")).read_text()
            assert sha256((directory / (batch + ".jsonl")).read_bytes()).hexdigest() in log
    return manifest


def records(directory, name):
    events = [json.loads(line) for line in (directory / (name + ".jsonl")).read_text().splitlines()]
    for event, key in zip(events, schedule(BATCHES[name]), strict=True):
        assert tuple(event[k] for k in ("host", "arm", "run", "round")) == key
    return events


def dense(log):
    rows = []
    for item in log:
        nodes, errors, view, read = item
        assert errors == 0 and min(nodes, view, read) > 0
        if nodes >= 96 * 10:
            rows.append(item)
    return rows


def samples(event):
    assert event["complete"] and "failure" not in event and event["exit_before_stop"] is None
    assert len(event["load"]) == 3 and min(event["load"]) >= 0
    x, y = event["point"]
    assert x == 640 and 0 < y < 720
    previous = event["visible"]
    assert previous > event["start"] > 0
    assert len(event["clicks"]) == CLICKS
    initial = dense(event["initial"])
    assert initial
    traces = list(event["initial"])
    draws = [initial[0]]
    for post, changed, log in event["clicks"]:
        assert previous < post < changed
        previous = changed
        one, = dense(log)
        draws.append(one)
        traces.extend(log)
    assert traces == event["all"]
    assert len({draw[0] for draw in dense(traces)}) == 1
    rows = []
    for index, (nodes, _, view, read) in enumerate(draws):
        phase = "cold" if index == 0 else "settle" if index <= 2 else "warm"
        rows.append([event["host"], event["arm"], event["run"], index, nodes,
                     view/1000, read/1000, event["round"], phase, 1 + index%2])
    return rows


def stats(pool):
    data = sorted(pool)
    halves = len(data) // 2
    return [median(data), median(data[:halves]), median(data[-halves:]), min(data), max(data)]


def regenerate(directory):
    verify_sources(directory)
    rows, launches, pairs, summary = [], [], [], []
    counts = set()
    for batch in BATCHES:
        for event in records(directory, batch):
            draw = samples(event)
            counts.add(draw[0][4])
            if batch == "pilot":
                continue
            rows.extend(draw)
            warm = [s[6] for s in draw if s[8] == "warm"]
            launches.append([event["host"], event["arm"], event["run"], event["round"],
                             len(dense(event["initial"])), draw[0][6], *stats(warm), event["load"][0]])
    assert len(counts) == 1
    for host in HOSTS:
        for r in range(1, 9):
            trial = [x for x in launches if x[0] == host and x[3] == r]
            old, new = (next(x[6] for x in trial if x[1] == arm) for arm in ARMS)
            pairs.append([host, r, trial[0][1], old, new, 100*(1-new/old)])
        for arm in ARMS:
            group = [x for x in launches if x[:2] == [host, arm]]
            for phase, column in [("cold", 5), ("warm", 6)]:
                summary.append([host, arm, phase, len(group), *stats([x[column] for x in group])])
        effects = [p[-1] for p in pairs if p[0] == host]
        print(host, "wins", sum(x > 0 for x in effects), "reduction % median, quartiles, range", stats(effects))
    return {
        "samples.csv": table("host arm run draw nodes view_us read_us round phase selected", rows),
        "launches.csv": table("host arm run round initial_draws cold_us median_us q1_us q3_us min_us max_us load_1m", launches),
        "pairs.csv": table("host round first baseline_us candidate_us reduction_pct", pairs),
        "summary.csv": table("host arm phase n median_us q1_us q3_us min_us max_us", summary),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--directory", type=Path, default=RAW)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("enable assertions")
    for name, data in regenerate(args.directory).items():
        path = args.directory / name
        if args.write:
            with path.open("x") as out:
                out.write(data)
        else:
            assert path.read_text() == data
        print(name, len(data.splitlines()) - 1, "rows")
