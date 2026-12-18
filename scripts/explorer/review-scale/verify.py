"""Check every outcome, event timing and materialized row count before pooling."""
import argparse
from collections import defaultdict
import csv
import gzip
import io
import json
from pathlib import Path
import re
from statistics import median

from record import CASES, ROOT, SOURCES, sha, sources, test_name

METRICS = ["capture", "collect", "prepare", "replay", "complete", "reply"]
PHASES = ["stale", "apply", "undo"]
DIR = ROOT / "scripts/explorer/raw/review-scale"


def ready(n):
    direction, old, new = ("undo", "Unsent draft: ", "Draft: ") if n == 3 else (
        "apply", "Draft: ", "Unsent draft: ")
    return ("undo" if n == 3 else "preview",
            f'ready {n} {direction} "{old}" -> "{new}" | all drafts | approve {n} or decline {n}')


DIALOG = [
    ("", "connected | scale"), ready(1),
    ("approve 1", "stale 1"), ("approve 1", "error wrong review id"), ready(2),
    ("approve 2", "written 2 | status checks the watcher reload"),
    ("status", "loaded applied"), ready(3), ("approve 2", "error wrong review id"),
    ("approve 3", "written 3 | status checks the watcher reload"), ("status", "loaded original"),
]


def parse(run, host, arm):
    layout, rows, consumers = run["case"].split("-")
    rows, consumers = int(rows), int(consumers)
    text = run["output"]
    assert run["code"] == 0 and "1 passed; 0 failed" in text
    replies = [json.loads(s) for s in re.findall(r"scale_reply (\{.*\})", text)]
    assert [(r["command"], r["answer"]) for r in replies] == [
        (verb, "review " + response) for verb, response in DIALOG]
    case, = [json.loads(s) for s in re.findall(r"scale_case (\{.*\})", text)]
    assert case["selected"] == ["1", "3", "3", "4", "4"]
    assert (case["layout"], case["rows"], case["consumers"]) == (layout, rows, consumers)
    stamps = re.findall(r"review_timing id=(\d+) capture_ns=(\d+) replay_ns=(\d+) "
                        r"collect_ns=(\d+) complete_ns=(\d+)", text)
    ready_replies = [r for r in replies if r["command"] in ("preview", "undo")]
    samples = []
    for i, (phase, n, stamp, reply) in enumerate(zip(
            PHASES, case["materialized"], stamps, ready_replies, strict=True), 1):
        assert 4 * consumers <= n <= rows * consumers
        assert n == rows * consumers if layout == "dense" else n < rows * consumers
        token, capture, replay, collect, complete = map(int, stamp)
        assert token == i and capture > collect > 0 and replay > 0 and complete > 0
        total = reply["elapsed_ns"]
        assert total >= capture + replay + complete
        samples.append([host, arm, layout, rows, consumers, run["run"], phase, n, *(
            value / 1000 for value in (capture, collect, capture - collect, replay, complete, total))])
    return samples


def runs(directory, arm, host, current=None):
    stem = directory / f"{arm}-{host}"
    header, *records = (json.loads(line) for line in stem.with_suffix(".jsonl").read_text().splitlines())
    assert header["renderer"] == host and header["arm"] == arm
    assert header["test"] == test_name(host)
    assert re.fullmatch("[a-f0-9]{64}", header["binary"])
    files = json.loads(gzip.decompress(stem.with_suffix(".json.gz").read_bytes()))
    assert set(files) == set(SOURCES)
    assert header["inputs"] == {key: sha(v.encode()) for key, v in files.items()}
    if current is not None:
        assert files == current, "source drift, use --snapshot for the recorded version"
    assert [(r["run"], r["case"]) for r in records] == [
        (n, case) for n in (1, 2) for case in (CASES if n == 1 else reversed(CASES))]
    failures = [(r["case"], r["run"]) for r in records if r["code"] != 0]
    if failures:
        old, *retried = (json.loads(line) for line in
                         stem.with_suffix(".retry.jsonl").read_text().splitlines())
        assert old == header
        assert [(r["case"], r["run"]) for r in retried] == failures
        replacements = iter(retried)
        records = [r if r["code"] == 0 else next(replacements) for r in records]
    return [sample for r in records for sample in parse(r, host, arm)]


def table(columns, data):
    out = io.StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(columns)
    writer.writerows(data)
    return out.getvalue()


def reports(samples):
    keys = ["renderer", "arm", "layout", "rows", "consumers"]
    raw = table(keys + ["run", "phase", "visible_rows"] + [m + "_us" for m in METRICS], samples)
    pools = defaultdict(list)
    for row in samples:
        for metric, value in zip(METRICS, row[8:], strict=True):
            pools[(*row[:5], metric)].append(value)
    summary = table(keys + ["metric", "n", "median_us", "min_us", "max_us", "over_8330_us"], [
        [*key, len(v), f"{median(v):.1f}", f"{min(v):.1f}", f"{max(v):.1f}",
         sum(x > 8330 for x in v)] for key, v in sorted(pools.items())])
    return {"samples.csv": raw, "summary.csv": summary}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--snapshot", action="store_true")
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--directory", type=Path, default=DIR)
    parser.add_argument("--arms", nargs="+", default=["baseline", "optimized"])
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("enable assertions")
    samples = []
    for arm in args.arms:
        current = None if args.snapshot or arm != args.arms[-1] else sources()
        for host in ("gpui", "rune"):
            samples.extend(runs(args.directory, arm, host, current))
    for name, data in reports(samples).items():
        path = args.directory / name
        if args.write:
            with path.open("x") as out:
                out.write(data)
        else:
            assert data == path.read_text()
    print("Verified", len(samples), "previews", args.arms)


if __name__ == "__main__":
    main()
