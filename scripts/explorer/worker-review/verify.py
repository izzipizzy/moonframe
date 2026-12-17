"""Offline validation and summaries of scripted worker/control pairs."""
import argparse
from collections import defaultdict
import gzip
import json
from pathlib import Path
from statistics import median


def events(run, renderer):
    arm = run["arm"]
    prefix = {"gpui": "e2e", "rune": "tests"}[renderer]
    assert run["test"] == f"{prefix}::command_palette::journey::{arm}::{arm}_review"
    assert run["code"] == 0 and "1 passed" in run["output"]
    trace = []
    for line in run["output"].splitlines():
        for event in ("review", "draw"):
            tag = arm + "_" + event + " "
            if tag + "{" in line:
                trace.append((event, json.loads(line.rsplit(tag, 1)[1])))
    return trace


def check(run, renderer, measurements):
    arm = run["arm"]
    worker = arm == "worker"
    trace = events(run, renderer)
    phases = (["Stale"] if worker else []) + ["Refuse", "Apply", "Undo"]
    assert len(trace) == len(phases) * 2
    last_draw = 0
    for i, phase in enumerate(phases):
        (first, attempt), (second, draw) = trace[i*2:i*2+2]
        assert first == "review" and second == "draw"
        assert attempt["phase"] == phase
        assert attempt["approved"] is (phase in ("Apply", "Undo"))
        assert attempt["query_bytes"] == {"Stale": 3, "Undo": 9}.get(phase, 4)
        if i:
            previous = trace[i*2-1][1]
            assert (attempt["revision"] != previous["revision"]) is (phase == "Undo")
            assert draw["before"][2:] == previous["visible"][2:]
        assert (draw["revision"] == attempt["revision"]) is (phase == "Refuse")
        assert draw["label"] == ("No commands found" if phase == "Apply" else "No matching commands")
        frame = draw["draw" if renderer == "gpui" else "commit"]
        assert frame > last_draw
        last_draw = frame
        for x, y, width, height in (draw["before"], draw["visible"]):
            assert min(x, y) >= 0 and min(width, height) > 0
            assert x + width <= 1760 and y + height <= 1080
        assert (draw["before"][2] != draw["visible"][2]) is attempt["approved"]
        assert attempt["through_disk_us"] <= draw["through_draw_us"]
        timings = measurements[(renderer, arm, phase)]
        timings["draw"].append(draw["through_draw_us"])
        if worker:
            assert draw["open"] and draw["focused"]
            begin, end = attempt["replay_start_us"], attempt["replay_end_us"]
            assert 0 < attempt["snapshot_us"] <= begin < end <= attempt["through_disk_us"]
            timings["snapshot"].append(attempt["snapshot_us"])
            timings["replay"].append(end - begin)
            if phase == "Stale":
                start, settled = attempt["input_us"]
                assert begin <= start < settled <= attempt["through_disk_us"]
                timings["input"].append(settled-start)
                timings["overlap"].append(max(0, min(settled, end)-start))
            else:
                assert attempt["input_us"] is None
            if phase != "Refuse":
                timings["approval"].append(attempt["recheck_us"])
        else:
            assert not draw["reopened"] and attempt["renderer"] == renderer
            timings["preview"].append(attempt["preview_us"])


def main():
    from record import SOURCES, sha, sources

    if not __debug__:
        raise SystemExit("Assertions must be enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--snapshot", type=Path)
    parser.add_argument("files", type=Path, nargs="+")
    args = parser.parse_args()
    frozen = json.loads(gzip.decompress(args.snapshot.read_bytes())) if args.snapshot else sources()
    assert set(frozen) == set(SOURCES)
    inputs = {k: sha(v.encode()) for k, v in frozen.items()}
    measurements = defaultdict(lambda: defaultdict(list))
    binaries = {}
    for path in args.files:
        data = json.loads(path.read_bytes())
        renderer = data["renderer"]
        assert data["inputs"] == inputs, path
        executable = data["executable_sha256"]
        assert len(executable) == 64 and binaries.setdefault(renderer, executable) == executable
        assert sorted(run["arm"] for run in data["runs"]) == ["mounted", "worker"]
        for run in data["runs"]:
            check(run, renderer, measurements)
    print("Microseconds, median (min..max)")
    for key, series in sorted(measurements.items()):
        stats = [f"{name} {median(xs)} ({min(xs)}..{max(xs)})" for name, xs in series.items()]
        print(*key, len(series["draw"]), *stats)
    print("Non-stale phases pooled, microseconds")
    for renderer in sorted(binaries):
        for metric in ("preview", "snapshot", "replay", "approval"):
            values = [n for (host, _, phase), series in measurements.items()
                      if renderer == host and phase != "Stale" for n in series.get(metric, [])]
            print(renderer, metric, len(values), median(values), min(values), max(values),
                  "over 8.33 ms", sum(n > 8330 for n in values))


if __name__ == "__main__":
    main()
