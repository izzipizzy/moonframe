"""Check both terminal transcripts, live selection and draw observations, then summarize."""
import argparse
from collections import defaultdict
import csv
import gzip
import io
import json
from pathlib import Path
import re
from statistics import median

from record import ROOT, SOURCES, sha, sources, test_name


def steps(app):
    inbox = app == "inbox"
    old, new = ("Draft: ", "Unsent draft: ") if inbox else ("No matching commands", "No commands found")
    scope = "component-wide draft prefix | " if inbox else ""

    def ready(n, undo=False):
        left, right = (new, old) if undo else (old, new)
        direction = "undo" if undo else "apply"
        return ("undo" if undo else "preview", f'ready {n} {direction} "{left}" -> "{right}"'
                f' | {scope}approve {n} or decline {n}')

    wrong = "error wrong review id"
    initial = [
        ("", f"connected | disposable Inbox | {scope}click a conversation, then enter preview"),
        ("preview", "error select a conversation or wait for reload"),
        ("undo", "error wrong direction"),
    ] if inbox else [
        ("", "connected | disposable Cairn | open Commands, type zzq, then enter preview"),
        ("undo", "error wrong direction"),
        ("preview", "error no eligible empty label"),
    ]
    return initial + [
        ready(1), ("approve 999", wrong), ("decline 1", "declined 1"),
        (2 if inbox else 3, old),
        ready(2), ("approve 2", "stale 2"), ("approve 2", wrong),
        (3 if inbox else 4, old),
        ready(3), ("approve 3", "written 3 | status checks the watcher reload"),
        ("status", "loaded applied"), (3 if inbox else 4, new),
        ready(4, True),
    ] + ([("approve 3", wrong), (4, new)] if inbox else []) + [
        ("approve 4", "written 4 | status checks the watcher reload"),
        ("status", "loaded original"), (4 if inbox else 9, old),
    ]


def check(run, host, costs):
    app = run["app"]
    assert run["test"] == test_name(host, app)
    assert run["code"] == 0 and "1 passed; 0 failed" in run["output"]
    inbox = app == "inbox"
    family = "inbox" if inbox else "interactive"
    events = re.findall(f"{family}_(draw|reply) " + r"(\{.*\})", run["output"])
    times = re.findall(r"review_timing id=(\d+) capture_ns=(\d+) replay_ns=(\d+)", run["output"])
    assert [n for n, _, _ in times] == ["1", "2", "3", "4"]
    last = 0
    count = 0
    for (kind, text), (command, expected) in zip(events, steps(app), strict=True):
        data = json.loads(text)
        if isinstance(command, int):
            assert kind == "draw"
            if inbox:
                assert data["selected"] == str(command) and data["prefix"] == expected
                sample = data["sample"]
            else:
                assert data["label"] == expected and data["query_bytes"] == command and data["focused"]
                sample = data
            assert sample["draw"] > last
            last = sample["draw"]
            x, y, w, h = sample["visible"]
            assert x >= 0 and y >= 0 and w > 0 and h > 0
            assert x + w <= 1760 and y + h <= 1080
        else:
            assert kind == "reply" and data["command"] == command
            assert data["answer"] == "review " + expected
            if expected.startswith("ready "):
                _, capture, replay = times[count]
                count += 1
                a, b, total = int(capture) / 1000, int(replay) / 1000, data["elapsed_us"]
                assert a > 0 and b > 0 and a + b < total + 1
                for label, value in (("capture", a), ("replay", b), ("reply", total)):
                    costs[(host, app, label)].append(value)
    assert count == len(times)


def verify(directory, snapshot=False):
    files = json.loads(gzip.decompress((directory / "sources.json.gz").read_bytes()))
    assert set(files) == set(SOURCES)
    # The measured runs used separate module imports. The later control
    # runs compiled the shared controller once per renderer test crate.
    post = directory / "sources-wired.json.gz"
    latest = json.loads(gzip.decompress(post.read_bytes())) if post.exists() else files
    assert set(latest) == set(files)
    if not snapshot:
        assert latest == sources(), "working tree changed, use --snapshot for historical data"
    costs = defaultdict(list)
    for host in ("gpui", "rune"):
        binaries = set()
        for n in [1, 2, 3, 4] + (["wired"] if post.exists() else []):
            control = n == "wired"
            inputs = latest if control else files
            hashes = {key: sha(text.encode()) for key, text in inputs.items()}
            data = json.loads((directory / f"{host}-{n}.json").read_text())
            assert data["renderer"] == host
            assert data["inputs"] == hashes
            assert re.fullmatch("[0-9a-f]{64}", data["binary"])
            if not control:
                binaries.add(data["binary"])
            order = ["cairn", "inbox"] if n in (2, 4) else ["inbox", "cairn"]
            assert [run["app"] for run in data["runs"]] == order
            for run in data["runs"]:
                check(run, host, defaultdict(list) if control else costs)
        assert len(binaries) == 1
    return costs


def summary(costs):
    output = io.StringIO()
    rows = csv.writer(output, lineterminator="\n")
    rows.writerow(["renderer", "app", "metric", "n", "median_us", "min_us",
                   "max_us", "over_8330_us"])
    for group, values in sorted(costs.items()):
        rows.writerow([*group, len(values), f"{median(values):.1f}", f"{min(values):.1f}",
                       f"{max(values):.1f}", sum(v > 8330 for v in values)])
    return output.getvalue()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--snapshot", action="store_true", help="use recorded source texts")
    parser.add_argument("--directory", type=Path, default=ROOT / "scripts/explorer/raw/second-review")
    parser.add_argument("--write-summary", action="store_true", help="create a new summary.csv")
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("Run without Python optimization to enable assertions")
    report = summary(verify(args.directory, args.snapshot))
    path = args.directory / "summary.csv"
    if args.write_summary:
        with path.open("x") as out:
            out.write(report)
    elif path.exists():
        assert path.read_text() == report
    print(report, end="")


if __name__ == "__main__":
    main()
