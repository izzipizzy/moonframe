"""Validate scripted terminal conversations and drawn labels without starting a host."""
import argparse
import gzip
import json
from pathlib import Path
import re
from statistics import median

from record import ROOT, SOURCES, digest, sources, test_name


OLD = "No matching commands"
NEW = "No commands found"


def ready(number, undo=False):
    before, after, command = (NEW, OLD, "undo") if undo else (OLD, NEW, "preview")
    direction = "undo" if undo else "apply"
    return (command, f'ready {number} {direction} "{before}" -> "{after}"'
            f' | approve {number} or decline {number}')


STEPS = [
    ("", "connected | disposable Cairn | open Commands, type zzq, then enter preview"),
    ("undo", "error wrong direction"),
    ("preview", "error no eligible empty label"),
    ready(1),
    ("approve 999", "error wrong review id"),
    ("decline 1", "declined 1"),
    (3, OLD),
    ready(2),
    ("approve 2", "stale 2"),
    ("approve 2", "error wrong review id"),
    (4, OLD),
    ready(3),
    ("approve 3", "written 3 | status checks the watcher reload"),
    ("status", "loaded applied"),
    (4, NEW),
    ready(4, True),
    ("approve 4", "written 4 | status checks the watcher reload"),
    ("status", "loaded original"),
    (9, OLD),
]


def check(record, host, hashes, previews, writes):
    assert record["renderer"] == host and record["test"] == test_name(host)
    assert record["code"] == 0 and "1 passed; 0 failed" in record["output"]
    assert record["inputs"] == hashes
    assert re.fullmatch("[0-9a-f]{64}", record["binary"])
    trace = re.findall(r"interactive_(draw|reply) (\{.*\})", record["output"])
    last = 0
    for (kind, raw), (step, expected) in zip(trace, STEPS, strict=True):
        event = json.loads(raw)
        if isinstance(step, int):
            assert kind == "draw" and event["draw"] > last
            last = event["draw"]
            assert event["focused"] is True and event["query_bytes"] == step
            assert event["label"] == expected
            x, y, w, h = event["visible"]
            assert x >= 0 and y >= 0 and w > 0 and h > 0
            assert x + w <= 1760 and y + h <= 1080
        else:
            assert kind == "reply" and event["command"] == step
            assert event["answer"] == "review " + expected
            assert 0 <= event["elapsed_us"] < 15_000_000
            if expected.startswith("ready "):
                previews.append(event["elapsed_us"])
            if expected.startswith("written "):
                writes.append(event["elapsed_us"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--snapshot", action="store_true", help="use recorded source texts")
    parser.add_argument("--directory", type=Path,
                        default=ROOT / "scripts/explorer/raw/interactive-review")
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("Run without Python optimization to enable assertions")
    files = json.loads(gzip.decompress((args.directory / "sources.json.gz").read_bytes()))
    assert set(files) == set(SOURCES)
    if not args.snapshot:
        assert files == sources(), "working tree changed, use --snapshot for historical data"
    hashes = {key: digest(text.encode()) for key, text in files.items()}
    for host in ("gpui", "rune"):
        binaries, previews, writes = set(), [], []
        for n in range(1, 4):
            record = json.loads((args.directory / f"{host}-{n}.json").read_text())
            check(record, host, hashes, previews, writes)
            binaries.add(record["binary"])
        assert len(binaries) == 1
        for label, values in (("ready", previews), ("written", writes)):
            print(f"{host} {label} n={len(values)} median={median(values)} us"
                  f" range={min(values)}..{max(values)}")


if __name__ == "__main__":
    main()
