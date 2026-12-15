"""Recompute the postmortem tables from recorded samples. No dependencies."""

from collections import defaultdict
from csv import DictReader
from math import ceil
from pathlib import Path
from statistics import median

from stages import STAGES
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


def windows():
    header("Two visible windows, tracing disabled")
    controls = list(collect(RAW / "windows", trace=False))
    for host in HOSTS:
        for build in ("before", "after"):
            rows = [r for r in controls if r["host"] == host and r["sample"]
                    and r["batch"].startswith(build)]
            summary(f"{host} {build}", [r["visible_us"] / 1000 for r in rows])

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
