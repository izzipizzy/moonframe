"""Recompute the postmortem tables from recorded samples. No dependencies."""

from collections import defaultdict
from csv import DictReader
from math import ceil
from pathlib import Path
from statistics import median

from latency import frame_starts, split
from stages import STAGES
from view_cost import CONTROLS, PROBES, schedule
from windows import HOSTS, collect

HERE = Path(__file__).resolve().parent
RAW = HERE / "raw"


def series(path, *keys, warm=10):
    groups = defaultdict(list)
    with path.open(newline="") as source:
        for row in DictReader(source):
            group = groups[tuple(row[k] for k in keys)]
            if int(row["sample"]) != len(group):
                raise ValueError(f"{path}: duplicate or missing sample in {keys}")
            group.append(row)
    if not groups or any(len(group) != warm + 1 for group in groups.values()):
        raise ValueError(f"{path}: expected a warmup and {warm} runs per group")
    return {key: group[1:] for key, group in groups.items()}


def summary(label, values):
    values = sorted(values)
    p95 = values[ceil(len(values) * 0.95) - 1]
    print(f"| {label} | {len(values)} | {median(values):.4f} | {p95:.3f} | "
          f"{values[0]:.3f} | {values[-1]:.3f} |")


def header(title):
    print(f"\n## {title}\n")
    print("| Run | n | Median | p95 | Min | Max |")
    print("| --- | ---: | ---: | ---: | ---: | ---: |")


def screen():
    header("First campaign, Finder reference")
    prior = series(HERE / "expansion-ms.csv")[()]
    for app in ("finder", "gpui", "rune"):
        summary(app, [float(r[f"{app}_{i}"]) for i in (1, 2) for r in prior])
    header("Second campaign, tracing disabled")
    groups = series(RAW / "visible.csv", "series", "variant")
    for name in ("rune-before", "rune-both", "gpui"):
        combined = []
        for batch in "AB":
            times = [int(r["visible_us"]) / 1000 for r in groups[batch, name]]
            summary(f"{name} {batch}", times)
            combined.extend(times)
        summary(name, combined)


def stages():
    header("Tracing enabled, intervals within each click")
    for name in ("rune-before", "rune-viewport", "rune-both", "gpui",
                 "rune-submitted", "gpui-submitted"):
        rows = series(RAW / f"{name}.csv")[()]
        steps = [key for key, _ in STAGES] + ["build", "built"]
        if name.endswith("-submitted"):
            steps.append("submitted")
        left = "press"
        for right in [*steps, "visible_us"]:
            durations = [(int(r[right]) - int(r.get(left, 0))) / 1000 for r in rows]
            if min(durations) < 0:
                raise ValueError(f"{name} has a negative interval at {right}")
            summary(f"{name} {left} → {right}", durations)
            left = right
        summary(f"{name} total", [int(r["visible_us"]) / 1000 for r in rows])


def inbox(title, *paths):
    header(title)
    groups = defaultdict(list)
    for path in paths:
        batch = series(RAW / path, "mode", "count", warm=30)
        if groups and groups.keys() != batch.keys():
            raise ValueError(f"inconsistent experiments in {path}")
        for key, rows in batch.items():
            groups[key].extend(rows)
    for (mode, count), rows in groups.items():
        reads = int(count) if mode == "column" else 64
        if any(int(r["rows_read"]) != reads or
               (mode == "list" and int(r["tail_reads"]) != reads) for r in rows):
            raise ValueError(f"unexpected read count for {mode} {count}")
        for key in ["publish_us", "tail_us"] if mode == "list" else ["publish_us"]:
            summary(f"{mode} {count} {key[:-3]} ({reads} rows)",
                    [int(r[key]) / 1000 for r in rows])


def races():
    header("Filter race, identical recorded actions")
    for build in ("full", "isolated"):
        combined = []
        for batch, suffix in [("A", ""), ("B", "-b")]:
            rows = series(RAW / f"race-{build}{suffix}.csv", warm=30)[()]
            combined.extend(rows)
            summary(f"{build} {batch} replay", [int(r["replay_us"]) / 1000 for r in rows])
        for key in ("replay_us", "last_edit_to_apply_us"):
            summary(f"{build} {key[:-3]}", [int(r[key]) / 1000 for r in combined])


def two_inboxes():
    header("Two inboxes, offline release replay")
    groups = series(RAW / "two-inbox.csv", "batch", "mode", warm=30)
    order = ("full", "isolated", "isolated", "full")
    if list(groups) != [(str(i), mode) for i, mode in enumerate(order)]:
        raise ValueError("unexpected inbox replay batch order")
    for mode in ("full", "isolated"):
        combined = []
        for (batch, label), rows in groups.items():
            if label == mode:
                combined.extend(rows)
                summary(f"{mode} batch {batch} replay", [int(r["replay_us"]) / 1000 for r in rows])
        for key in ("replay_us", "apply_pair_us"):
            summary(f"{mode} {key[:-3]}", [int(r[key]) / 1000 for r in combined])


def attribution():
    header("View attribution and shared anchors, offline release replay")
    groups = series(RAW / "host-attribution.csv", "run", "batch", "mode", warm=30)
    runs = ("before-a", "after-a", "after-b", "before-b")
    order = ("full", "isolated", "isolated", "full")
    if list(groups) != [(run, str(i), mode) for run in runs for i, mode in enumerate(order)]:
        raise ValueError("unexpected attribution run or batch order")
    for mode in ("full", "isolated"):
        for build in ("before", "after"):
            combined = []
            for run in (f"{build}-a", f"{build}-b"):
                rows = [r for (name, _, label), batch in groups.items()
                        if name == run and label == mode for r in batch]
                summary(f"{mode} {run} apply pair", [int(r["apply_pair_us"]) / 1000 for r in rows])
                combined.extend(rows)
            for key in ("apply_pair_us", "replay_us"):
                summary(f"{mode} {build} {key[:-3]}", [int(r[key]) / 1000 for r in combined])


def controls(folder):
    samples = list(collect(folder, trace=False))
    for host in HOSTS:
        for build in ("before", "after"):
            rows = [r for r in samples if r["host"] == host and r["sample"]
                    and r["batch"].startswith(build)]
            summary(f"{host} {build}", [r["visible_us"] / 1000 for r in rows])


def windows():
    header("Two visible windows, tracing disabled")
    controls(RAW / "windows")
    header("Two visible windows, traced across a restart")
    traces = list(collect(RAW / "windows", trace=True))
    for host in HOSTS:
        rows = [r for r in traces if r["host"] == host and r["sample"]]
        for label, start, end in (
            ("post to enqueue", None, "enqueue"),
            ("enqueue to publish", "enqueue", "published"),
            ("publish to accept", "published", "accepted"),
            ("accept to build", "accepted", "built"),
            ("build to draw callback", "built", "observed_draw"),
            ("draw callback to visible", "observed_draw", "visible_us"),
            ("post to visible", None, "visible_us"),
        ):
            summary(f"{host} {label}", [(r[end] - (r[start] if start else 0)) / 1000 for r in rows])


def shared_stages():
    header("Shared workspace, two inboxes in release mode")
    for suffix, label in (("-contended", "first"), ("", "repeat")):
        runs = series(RAW / f"inbox-stages{suffix}.csv", "batch", "mode", warm=30)
        if list(runs) != list(zip("0123", ("full", "isolated", "isolated", "full"))):
            raise ValueError("unexpected inbox stages order")
        for mode in ("full", "isolated"):
            rows = [r for (_, m), batch in runs.items() if m == mode for r in batch]
            for stage in ("view", "rows", "other"):
                values = [sum(int(r[f"{side}_{stage}_ns"]) for side in ("left", "right"))
                          for r in rows]
                summary(f"{label} {mode} {stage}", [v / 1e6 for v in values])
            summary(f"{label} {mode} apply pair", [int(r["apply_pair_ns"]) / 1e6 for r in rows])


def view_cost():
    folder = RAW / "view-cost"
    for name, builds in (("inbox", CONTROLS), ("probe", PROBES)):
        title = "Release controls" if name == "inbox" else "Row probes"
        header(f"{title}, paired inbox updates (ms unless marked %)")
        groups = defaultdict(list)
        with (folder / f"{name}.csv").open(newline="") as source:
            for row, expected in zip(DictReader(source), schedule(builds), strict=True):
                if tuple(row[k] for k in ("build", "batch", "mode", "sample")) != expected:
                    raise ValueError(f"unexpected replay order at {expected}")
                check_view(row, name == "probe")
                if int(row["sample"]):
                    groups[row["mode"], row["build"]].append(row)
        for mode, build in sorted(groups, key=lambda key: (key[0], builds.index(key[1]))):
            rows = groups[mode, build]
            label = f"{mode} {build}"
            summary(f"{label} pair", [int(r["apply_pair_ns"]) / 1e6 for r in rows])
            stages = ("view", "root", "calls", "children") if name == "probe" else ("view", "rows")
            for stage in stages:
                pair = [sum(int(r[f"{side}_{stage}_ns"]) for side in ("left", "right"))
                        for r in rows]
                summary(f"{label} {stage}", [v / 1e6 for v in pair])
                summary(f"{label} {stage} % of pair",
                        [100 * v / int(r["apply_pair_ns"]) for r, v in zip(rows, pair)])
        for mode in ("full", "isolated"):
            comparisons = zip(groups[mode, builds[0]], groups[mode, builds[-1]], strict=True)
            summary(f"{mode} paired savings", [(int(a["apply_pair_ns"]) - int(b["apply_pair_ns"]))
                                               / 1e6 for a, b in comparisons])

    header("Explorer, alternating visible selections")
    groups = series(folder / "explorer.csv", "build", "batch", warm=30)
    if list(groups) != list(zip(("before", "after", "after", "before"), "0123")):
        raise ValueError("unexpected Explorer order")
    for build in CONTROLS:
        rows = [r for (key, _), batch in groups.items() if key == build for r in batch]
        for row in rows:
            if (int(row["row"]) != (64 if int(row["sample"]) % 2 else 1)
                    or int(row["dispatch_ns"]) != sum(int(row[k]) for k in
                                                       ("view_ns", "update_ns", "other_ns"))):
                raise ValueError("invalid Explorer selection")
        for key in ("dispatch_ns", "view_ns"):
            summary(f"{build} {key[:-3]}", [int(r[key]) / 1e6 for r in rows])


def check_view(row, probe):
    if any(int(v) < 0 for key, v in row.items() if key.endswith("_ns")):
        raise ValueError("negative elapsed time")
    nested = ("_view_ns", "_rows_ns", "_other_ns", "_root_ns", "_calls_ns",
              "_children_ns", "_read_ns", "apply_pair_ns", "replay_ns")
    if sum(int(v) for key, v in row.items() if key.endswith("_ns")
           and not key.endswith(nested)) != int(row["replay_ns"]):
        raise ValueError("incorrect replay total")
    total = 0
    for side, request, reads in (("left", 3, 65), ("right", 2, 66)):
        def value(key):
            return int(row[f"{side}_{key}"])

        elapsed = value("install_ns") + value("restore_ns")
        if (value("request") != request or value("draws") != 1 or value("reads") != reads
                or value("view_ns") > value("install_ns") or value("rows_ns") > value("restore_ns")
                or value("view_ns") + value("rows_ns") + value("other_ns") != elapsed):
            raise ValueError(f"invalid {side} winner")
        if probe and (value("count") != 64 or value("nodes") != 897
                      or value("calls_ns") + value("children_ns") > value("read_ns")
                      or value("root_ns") + value("read_ns") > value("view_ns")):
            raise ValueError(f"invalid {side} probe")
        total += elapsed
    if total != int(row["apply_pair_ns"]):
        raise ValueError("incorrect pair total")


def host_stages():
    header("Two inboxes on the Mac, headless winner steps")
    runs = series(RAW / "inbox-hosts.csv", "renderer", "build", "batch", warm=5)
    for host in HOSTS:
        for build in ("Base", "Current"):
            rows = runs[host, build, "a"] + runs[host, build, "b"]
            for side in ("right", "left"):
                summary(f"{host} {build} {side}", [int(r[f"{side}_us"]) / 1000 for r in rows])

    header("Native trace controls in the VM, post to visible with tracing disabled")
    folder = RAW / "latency"
    controls(folder)
    header("Native host intervals in the VM, tracing enabled")
    joined = list(split(folder))
    for host, keys in (
        ("gpui", ("accept_to_apply", "apply_to_delivery", "delivery_to_build", "build_to_built")),
        ("rune", ("publish_to_wake", "wake_to_poll", "poll_to_drain", "drain_to_accept")),
    ):
        rows = [r for r in joined if r["host"] == host and r["sample"]]
        for key in keys:
            values = [r[key] / 1000 for r in rows if key != "wake_to_poll" or r[key] >= 0]
            if values:
                summary(f"{host} {key.replace('_', ' ')}", values)
        total = ("accepted", "built") if host == "gpui" else ("published", "accepted")
        summary(f"{host} {total[0]} to {total[1]}", [(r[total[1]] - r[total[0]]) / 1000 for r in rows])
        summary(f"{host} draw callback to visible",
                [(r["visible_us"] - r["observed_draw"]) / 1000 for r in rows])
        summary(f"{host} post to visible", [r["visible_us"] / 1000 for r in rows])


def rune_frames():
    header("Rune frame starts, separate VM run with optional upstream patch")
    rows = [r for r in frame_starts(RAW / "latency") if r["sample"]]
    for key in ("wake_to_last_event", "last_event_to_draw", "draw_to_acquire", "acquire",
                "acquired_to_poll", "wake_to_poll"):
        summary(key.replace("_", " "), [r[key] / 1000 for r in rows])


if __name__ == "__main__":
    print("# Interaction measurements\n")
    print("Milliseconds, excluding sample zero from each series. "
          "Nearest-rank p95 is the maximum for 10 observations. "
          "Extra decimal places retain arithmetic precision only.")
    screen()
    stages()
    inbox("Conversation list in the release workspace", "inbox.csv")
    races()
    for build in ("prior", "current"):
        inbox(f"Inbox control, {build} runtime", f"inbox-{build}-a.csv", f"inbox-{build}-b.csv")
    two_inboxes()
    attribution()
    windows()
    shared_stages()
    host_stages()
    rune_frames()
    view_cost()
