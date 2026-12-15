"""Run the release comparisons, or regenerate tables from the archived CSVs."""
import csv
import json
from pathlib import Path
import sys

from reader import validate
from report import header, series, summary
from view_cost import run, schedule

HERE = Path(__file__).resolve().parent
RAW = HERE / "raw" / "checked"
BUILDS = ("base", "after")
ORDER = ("base", "after", "after", "base")
SCENARIOS = ("prepend", "replace", "partial", "edit", "selection", "click")


def fixtures(folder, transfer=False):
    expected = json.loads((HERE / "raw" / "two-inbox.json").read_text())
    expected["sources"]["mounts"].update(left="fnv1a64-7319d9b60bc62986", right="fnv1a64-0f3a93f2a0b3e885")
    for build in BUILDS:
        data = (folder / f"{build}.json").read_bytes()
        if data != (folder / f"{build}Count.json").read_bytes():
            raise ValueError("allocation counters changed capture")
        record = json.loads(data)
        expected["sources"]["components"]["conversation-list"] = (
            "fnv1a64-a791e07a945924fe" if build == "base" and not transfer else "fnv1a64-e804b8051929e8f7"
        )
        if record != expected:
            raise ValueError("divergent inbox observations")


def sequence(counted):
    for sample in schedule(BUILDS):
        if not counted or int(sample[-1]) <= 3:
            yield sample


def collect(folder, name):
    if name == "explorer":
        for batch, build in enumerate(ORDER):
            for row in run(folder / f"explorer-{build}", "view-bench"):
                yield dict(batch=batch, build=build, **row)
    elif name in ("churn", "third"):
        for batch, build in enumerate(ORDER):
            for reuse in (False, True) if batch % 2 == 0 else (True, False):
                flags = ["--reuse"] if reuse else []
                for row in run(folder / f"{name}-{build}", *flags):
                    if row["reuse"] != str(reuse).lower():
                        raise ValueError("unexpected reuse mode")
                    yield dict(batch=batch, build=build, **row)
    else:
        counted = name == "count"
        for build, batch, mode, sample in sequence(counted):
            binary = folder / f"inbox-{build}{'Count' if counted else ''}"
            row, = run(binary, "sample", folder / f"{build}.json", mode)
            validate(row, counted)
            yield dict(build=build, batch=batch, mode=mode, sample=sample, **row)


def measure(folder, transfer=False):
    fixtures(folder, transfer)
    names = ["count", "explorer", "churn", "time"]
    if transfer:
        names.append("third")
    for name in names:
        with (folder / f"{name}.csv").open("w", newline="") as stream:
            writer = None
            for record in collect(folder, name):
                if writer is None:
                    writer = csv.DictWriter(stream, record.keys(), lineterminator="\n")
                    writer.writeheader()
                writer.writerow(record)


def rows(name, raw=RAW):
    with (raw / f"{name}.csv").open(newline="") as stream:
        return list(csv.DictReader(stream))


def churn(records):
    signatures = {}
    for row, expected in zip(records, cases(), strict=True):
        if tuple(row[k] for k in ("batch", "build", "scenario", "stage", "sample", "reuse")) != expected:
            raise ValueError(f"wrong replacement order at {expected}")
        key = expected[2:5]
        if (row["left_reads"], row["right_reads"], row["rows"]) != ("64", "64", "128"):
            raise ValueError("changed window size or read count")
        if (min(int(row[k]) for k in ("left_ns", "right_ns")) < 0 or
                int(row["left_ns"]) + int(row["right_ns"]) != int(row["ns"])):
            raise ValueError("incorrect install total")
        if signatures.setdefault(key, row["fingerprint"]) != row["fingerprint"]:
            raise ValueError(f"divergent result at {key}")


def cases(scenarios=SCENARIOS):
    for batch, build in enumerate(ORDER):
        modes = ("false", "true")
        for reuse in modes if batch % 2 == 0 else reversed(modes):
            for scenario in scenarios:
                yield str(batch), build, scenario, "initial", "0", reuse
                for n in range(31):
                    yield str(batch), build, scenario, "update", str(n), reuse


def memory(records):
    for row, key in zip(records, memory_cases(), strict=True):
        if tuple(row[k] for k in ("preview_bytes", "shift", "reuse_rows", "phase", "step", "count")) != key:
            raise ValueError(f"wrong heap sequence at {key}")
        if min(int(row[k]) for k in ("before_gc_bytes", "after_gc_bytes")) <= 0:
            raise ValueError("missing heap size")


def memory_cases():
    for size in ("80", "16384"):
        for shift in ("64", "2"):
            for reuse in ("false", "true"):
                yield size, shift, reuse, "baseline", "0", "0"
                for step in range(33):
                    length = 64 if shift == "64" else 64 + 2 * step
                    yield size, shift, reuse, "initial" if not step else "update", str(step), str(length)
                yield size, shift, reuse, "empty", "33", "0"


def report():
    print("# Checked row measurements\n")
    print("Generated by `scripts/explorer/checked.py`. See [methods and interpretation](checked-rows.md).")
    tables(RAW)


def tables(raw):
    for counted in (False, True):
        data = rows("count" if counted else "time", raw)
        for row, key in zip(data, sequence(counted), strict=True):
            if tuple(row[k] for k in ("build", "batch", "mode", "sample")) != key:
                raise ValueError(f"unexpected replay order at {key}")
            validate(row, counted)
        header("Allocation requests and bytes" if counted else "Two inboxes with row reuse, ms")
        for mode in ("full", "isolated"):
            for build in BUILDS:
                block = [r for r in data if r["build"] == build and r["mode"] == mode and int(r["sample"])]
                label = f"{mode} {build}"
                if counted:
                    for k in ("alloc", "realloc", "bytes", "child_alloc", "child_realloc", "child_bytes"):
                        summary(f"{label} {k}", [int(r["left_"+k]) + int(r["right_"+k]) for r in block])
                else:
                    for k in ("initial_ns", "apply_pair_ns"):
                        summary(f"{label} {k[:-3]}", [int(r[k])/1e6 for r in block])
                    summary(f"{label} views", [(int(r["left_view_ns"]) + int(r["right_view_ns"]))/1e6
                                               for r in block])
                    summary(f"{label} view share (%)", [100 * (int(r["left_view_ns"]) + int(r["right_view_ns"]))
                                                         / int(r["apply_pair_ns"]) for r in block])

    header("Explorer selection dispatch, ms")
    groups = series(raw / "explorer.csv", "batch", "build", warm=30)
    if list(groups) != list(zip("0123", ORDER)):
        raise ValueError("unexpected Explorer run")
    for build in BUILDS:
        block = [r for (_, b), group in groups.items() if b == build for r in group]
        for row in block:
            if (int(row["row"]) != (64 if int(row["sample"]) % 2 else 1)
                    or sum(int(row[k]) for k in ("view_ns", "update_ns", "other_ns")) != int(row["dispatch_ns"])):
                raise ValueError("bad Explorer sample")
        summary(build, [int(r["dispatch_ns"])/1e6 for r in block])

    data = rows("churn", raw)
    churn(data)
    header("Two installations without anchor refill, ms")
    for name in ("initial", *SCENARIOS):
        for reuse, label in (("false", "fresh"), ("true", "reuse")):
            for build in BUILDS:
                block = [r for r in data if r["build"] == build and r["reuse"] == reuse and
                         (r["stage"] == name or (r["scenario"] == name and int(r["sample"])))]
                summary(f"{name} {label} {build}", [int(r["ns"])/1e6 for r in block])

    print("\n## Owner Luau VM bytes after two GC calls\n")
    print("| Build | Preview bytes | Shift | Reuse | Empty start | Initial | Update 32 | Empty end |")
    print("| --- | ---: | ---: | --- | ---: | ---: | ---: | ---: |")
    for build in BUILDS:
        data = rows(f"{build}-memory", raw)
        memory(data)
        for i in range(0, len(data), 35):
            block = data[i:i + 35]
            size, shift, reuse = (block[0][k] for k in ("preview_bytes", "shift", "reuse_rows"))
            values = " | ".join(block[n]["after_gc_bytes"] for n in (0, 1, 33, 34))
            print(f"| {build} | {size} | {shift} | {reuse} | {values} |")


if __name__ == "__main__":
    if len(sys.argv) == 1:
        report()
    else:
        measure(Path(sys.argv[1]).resolve())
