"""Capture budget measurements using the review-scale fixtures and oracle."""
import argparse
import gzip
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[3]
DIR = ROOT / "scripts/explorer/raw/capture-budget"
sys.path.insert(0, str(ROOT / "scripts/explorer/review-scale"))
from record import CAPTURE, SOURCES, sha, test_name
from repeat import CASE, ORDER, HOSTS, measure
from verify import DIR as PRIOR, parse, reports, table


FILES = SOURCES + [CAPTURE + "/collect/" + path + ".rs"
                   for path in ("budget", "tests", "tests/scale")] + [
    "scripts/explorer/review-scale/repeat.py",
    "scripts/explorer/review-scale/verify.py",
    "crates/moonframe-core/src/node.rs",
    "crates/moonframe-core/src/node/layout.rs",
    "crates/moonframe-core/src/style.rs",
]


def original(host):
    with (PRIOR / f"optimized-{host}.jsonl").open() as file:
        return json.loads(file.readline())


def record(directory, old, new):
    files = {k: (ROOT / k).read_text() for k in FILES}
    inputs = {k: sha(v.encode()) for k, v in files.items()}
    binaries = {}
    for host in HOSTS:
        for arm, source in [("baseline", old), ("optimized", new)]:
            path = (source / f"optimized-{host}").resolve()
            digest = sha(path.read_bytes())
            if arm == "baseline":
                assert digest == original(host)["binary"]
            binaries[host, arm] = path, digest
    with (directory / "inputs.json.gz").open("xb") as out:
        out.write(gzip.compress(json.dumps(files).encode(), mtime=0))
    with (directory / "runs.jsonl").open("x") as out:
        print(json.dumps(dict(inputs=inputs)), file=out, flush=True)
        for host in HOSTS:
            for arm, index in ORDER:
                binary, digest = binaries[host, arm]
                event = measure(binary, host, arm, index)
                event.update(binary=digest, test=test_name(host))
                print(json.dumps(event), file=out, flush=True)
                print(host, arm, index, event["code"], event["elapsed_s"], flush=True)
                if event["code"]:
                    raise SystemExit("review journey failed")


def verify(directory, snapshot=False):
    files = json.loads(gzip.decompress((directory / "inputs.json.gz").read_bytes()))
    assert set(files) == set(FILES)
    if not snapshot:
        assert files == {k: (ROOT / k).read_text() for k in FILES}
    header, *events = (json.loads(line) for line in (directory / "runs.jsonl").read_text().splitlines())
    assert header["inputs"] == {k: sha(v.encode()) for k, v in files.items()}
    sequence = [(host, arm, index) for host in HOSTS for arm, index in ORDER]
    samples = []
    binaries = {}
    for event, key in zip(events, sequence, strict=True):
        host, arm, _ = key
        assert (event["renderer"], event["arm"], event["run"]) == key
        assert event["case"] == CASE and event["test"] == test_name(host)
        digest = event["binary"]
        assert re.fullmatch("[0-9a-f]{64}", digest)
        assert binaries.setdefault((host, arm), digest) == digest
        prior = original(host)
        assert (digest == prior["binary"]) == (arm == "baseline")
        assert {k for k in SOURCES if header["inputs"][k] != prior["inputs"][k]} == {CAPTURE + "/collect.rs"}
        samples.extend(parse(event, host, arm))
    return reports(samples)


def split(text):
    assert "1 passed; 0 failed" in text
    expected = [(layout, rows, iteration) for layout, rows in
                [("dense", 8), ("dense", 96), ("virtual", 1024)] for iteration in range(13)]
    sizes = {}
    samples = []
    records = re.findall(r"budget_split (\w+) (\d+) (\d+) (\d+) (\d+) (\d+) (\d+)", text)
    for record, key in zip(records, expected, strict=True):
        layout = record[0]
        rows, size, iteration, debug, guard, clone = map(int, record[1:])
        assert (layout, rows, iteration) == key
        assert size == sizes.setdefault((layout, rows), size) and 0 < size <= 4 * 1024 * 1024
        assert min(debug, guard, clone) > 0
        if iteration:
            samples.append([layout, rows, size, iteration, debug / 1000, guard / 1000, clone / 1000])
    return table(["layout", "rows", "bytes", "pass", "debug_us", "guard_us", "clone_us"], samples)
