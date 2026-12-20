"""Collect paired GPUI headless runs, or audit existing observations."""
import csv
from math import ceil, isfinite
import os
from pathlib import Path
from statistics import median
import subprocess
import sys

TEST = "e2e::inbox::independent_inbox_frames"
MODES = ("full", "current")
CASES = ("initial", "stale", "right", "left", "refresh")
FIELDS = "batch sample mode case total request gap prepaint paint paints views avatars left right".split()
STEPS = {"grow": 640, "shrink": 384, "expand": 640, "retry": 640}


def schedule():
    for batch in range(2):
        for sample in range(16):
            for mode in MODES if (batch + sample) % 2 == 0 else reversed(MODES):
                yield batch, sample, mode


def expected_geometry(mode):
    return [
        [step, owner, str(height), str(first), str(height // 64 + side),
         str(39 if mode == "full" else height // 64 + 1)]
        for step, height in STEPS.items()
        for side, (owner, first) in enumerate([("left", 50000), ("right", 50002)])
    ]


def collect(folder, binary):
    with (folder / "raw.csv").open("x") as out, (folder / "geometry.csv").open("x") as geo:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(FIELDS)
        geometry = csv.writer(geo, lineterminator="\n")
        geometry.writerow("mode step owner height first markers native".split())
        for batch, sample, mode in schedule():
            env = os.environ.copy()
            env.pop("GPUI_CURRENT", None)
            if mode == "current":
                env["GPUI_CURRENT"] = "1"
            result = subprocess.run(
                [binary.resolve(), "--exact", TEST, "--nocapture"], env=env, text=True,
                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=20,
            )
            lines = result.stdout.splitlines()
            frames = [line.removeprefix("frame_work ").split(",") for line in lines
                      if line.startswith("frame_work ")]
            observations = [line.removeprefix("geometry ").split(",") for line in lines
                            if line.startswith("geometry ")]
            if result.returncode or [f[0] for f in frames] != list(CASES) or observations != expected_geometry(mode):
                raise SystemExit(f"{batch} {sample} {mode}\n{result.stdout}")
            if batch == sample == 0:
                geometry.writerows([mode, *row] for row in observations)
            writer.writerows([batch, sample, mode, *row] for row in frames)
            out.flush()


def report(folder):
    with (folder / "geometry.csv").open() as file:
        observations = list(csv.reader(file))[1:]
    if observations != [[mode, *r] for mode in MODES for r in expected_geometry(mode)]:
        raise SystemExit("Unexpected geometry or native counts")
    with (folder / "raw.csv").open() as file:
        data = list(csv.DictReader(file))
    expected = [(str(b), str(s), m, c) for b, s, m in schedule() for c in CASES]
    if [tuple(row[k] for k in FIELDS[:4]) for row in data] != expected:
        raise SystemExit("Missing or out-of-order samples")
    signatures = {}
    for row in data:
        case = row["case"]
        if signatures.setdefault(case, row["avatars"]) != row["avatars"]:
            raise SystemExit(f"Avatar quad count changed in {case}")
        native = (64 if case == "initial" else 39) if row["mode"] == "full" else (
            6 if case == "initial" else 7)
        if case == "stale":
            native = 0
        times = [float(row[k]) for k in FIELDS[4:9]]
        if (int(row["paints"]) != int(case != "stale")
                or int(row["views"]) != int(case in ("initial", "right", "left"))
                or not all(isfinite(t) and t >= 0 for t in times)
                or times[0] < sum(times[1:])
                or row["left"] != row["right"] or int(row["left"]) != native):
            raise SystemExit(f"Invalid observation {row}")
    print("median/p95 ms", *FIELDS[4:9])
    for case in CASES:
        pairs = []
        for mode in MODES:
            rows = [r for r in data if r["mode"] == mode and r["case"] == case and r["sample"] != "0"]
            pairs.append([float(r["total"]) for r in rows])
            stats = []
            for key in FIELDS[4:9]:
                values = sorted(float(row[key]) for row in rows)
                stats.append(f"{median(values):.4f}/{values[ceil(.95 * len(values)) - 1]:.4f}")
            print(case, mode, *stats)
        print("current faster", sum(b < a for a, b in zip(*pairs, strict=True)), "/", len(rows))


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3):
        raise SystemExit("measure.py OUTPUT_DIRECTORY [GPUI_TEST_BINARY]")
    folder = Path(sys.argv[1])
    if len(sys.argv) == 3:
        collect(folder, Path(sys.argv[2]))
    report(folder)
