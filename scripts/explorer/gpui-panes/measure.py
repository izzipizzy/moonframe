"""Collect paired headless GPUI samples or report an existing CSV."""

import csv
from math import ceil
import os
from pathlib import Path
from statistics import median
import subprocess
import sys

TEST = "e2e::inbox::independent_inbox_frames"
CASES = ("initial", "stale", "right", "left", "refresh")
MODES = ("full", "trim")
SIDES = ("left", "right")
FRAME = "case total_ms request_ms gap_ms prepaint_ms paint_ms paints views avatars".split()
PANE = "trim mounts built shown constructed mount_ms items_ms".split()
HEADER = ["batch", "sample", "mode", *FRAME,
          *(f"{s}_{k}" for s in SIDES for k in PANE)]


def schedule():
    for batch in range(2):
        for sample in range(16):
            for mode in MODES if (batch + sample) % 2 == 0 else reversed(MODES):
                yield batch, sample, mode


def collect(path, binary):
    env = os.environ.copy()
    env.pop("GPUI_TRIM_SIBLING", None)
    with path.open("x", newline="") as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(HEADER)
        for batch, sample, mode in schedule():
            result = subprocess.run(
                [binary.resolve(), "--exact", TEST, "--nocapture"],
                env=env if mode == "full" else dict(env, GPUI_TRIM_SIBLING="1"),
                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=20,
            )
            rows = [line.split(" ", 1)[1].split(",") for line in result.stdout.splitlines()
                    if line.startswith(("pane_work ", "frame_work "))]
            if result.returncode or len(rows) != 3 * len(CASES):
                raise SystemExit(f"{batch} {sample} {mode}\n{result.stdout}")
            for i, case in enumerate(CASES):
                left, right, frame = rows[i * 3:i * 3 + 3]
                if ([left[0], right[0], frame[0]] != [*SIDES, case]
                        or len(frame) != len(FRAME)
                        or len(left) != len(PANE) + 1 or len(right) != len(left)):
                    raise SystemExit(result.stdout)
                writer.writerow([batch, sample, mode, *frame, *left[1:], *right[1:]])
            out.flush()


def report(path):
    with path.open() as file:
        data = list(csv.DictReader(file))
    expected = [(str(b), str(s), m, c) for b, s, m in schedule() for c in CASES]
    if [tuple(row[k] for k in HEADER[:4]) for row in data] != expected:
        raise SystemExit("Missing or out-of-order samples")
    fields = ["total_ms", "request_ms", "left_mount_ms", "left_items_ms",
              "right_mount_ms", "right_items_ms"]
    print("median/p95", *fields, "constructed left/right")
    for case in CASES:
        paired = []
        for mode in MODES:
            rows = [r for r in data if r["mode"] == mode and r["case"] == case
                    and r["sample"] != "0"]
            paired.append([float(r["total_ms"]) for r in rows])
            times = []
            for key in fields:
                values = sorted(float(row[key]) for row in rows)
                times.append(f"{median(values):.4f}/{values[ceil(.95 * len(values)) - 1]:.4f}")
            counts = sorted({(r["left_constructed"], r["right_constructed"]) for r in rows})
            print(case, mode, *times, counts)
        print("trim faster", sum(t < f for f, t in zip(*paired, strict=True)), "/", len(rows))


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3):
        raise SystemExit("measure.py CSV [GPUI_TEST_BINARY]")
    output = Path(sys.argv[1])
    if len(sys.argv) == 3:
        collect(output, Path(sys.argv[2]))
    report(output)
