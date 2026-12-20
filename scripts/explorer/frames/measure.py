"""Run the two patched inbox tests or summarize an existing pair of CSVs."""

import csv
from math import ceil
from pathlib import Path
from statistics import median
import subprocess
import sys

HOSTS = {
    "gpui": (
        "e2e::inbox::independent_inbox_frames",
        "initial stale right left refresh",
        "total request gap prepaint paint",
        "paints views avatars",
    ),
    "rune": (
        "tests::inbox::two_inboxes_keep_focus_scroll_and_paint_independent",
        "initial right left invalidate clean",
        "total view commit layout text paint apply",
        "commits views layout_nodes shaped instances animating",
    ),
}


def collect(binaries, output):
    output.mkdir(parents=True, exist_ok=True)
    for host, (_, _, times, counts) in HOSTS.items():
        with (output / f"{host}.csv").open("x", newline="") as f:
            fields = [name + "_ms" for name in times.split()]
            csv.writer(f, lineterminator="\n").writerow(
                ["batch", "sample", "case", *fields, *counts.split()]
            )
    for batch in range(2):
        for sample in range(16):
            for host in (HOSTS if (batch + sample) % 2 == 0 else reversed(HOSTS)):
                test, cases, times, counts = HOSTS[host]
                proc = subprocess.run(
                    [binaries / host, "--exact", test, "--nocapture"],
                    stdout=subprocess.PIPE,
                    stderr=subprocess.STDOUT,
                    text=True,
                    timeout=20,
                )
                rows = [
                    line.removeprefix("frame_work ").split(",")
                    for line in proc.stdout.splitlines()
                    if line.startswith("frame_work ")
                ]
                width = 1 + len(times.split()) + len(counts.split())
                if (proc.returncode or [r[0] for r in rows] != cases.split()
                        or any(len(r) != width for r in rows)):
                    raise SystemExit(f"{host} {batch} {sample}\n{proc.stdout}")
                with (output / f"{host}.csv").open("a", newline="") as f:
                    csv.writer(f, lineterminator="\n").writerows(
                        [batch, sample, *row] for row in rows
                    )


def report(output):
    for host, (_, cases, times, counts) in HOSTS.items():
        with (output / f"{host}.csv").open() as f:
            data = list(csv.DictReader(f))
        expected = [(str(b), str(s), c) for b in range(2)
                    for s in range(16) for c in cases.split()]
        if [(r["batch"], r["sample"], r["case"]) for r in data] != expected:
            raise SystemExit(f"Incomplete or out-of-order {host} data")
        print(host, "median/p95 ms", times, counts)
        for case in cases.split():
            rows = [r for r in data if r["case"] == case and r["sample"] != "0"]
            values = []
            for field in times.split():
                samples = sorted(float(r[field + "_ms"]) for r in rows)
                p95 = samples[ceil(0.95 * len(samples)) - 1]
                values.append(f"{median(samples):.4f}/{p95:.4f}")
            print(case, *values, *[sorted({r[k] for r in rows}) for k in counts.split()])


if __name__ == "__main__":
    if len(sys.argv) == 3:
        collect(Path(sys.argv[2]).resolve(), Path(sys.argv[1]))
    elif len(sys.argv) != 2:
        raise SystemExit("measure.py OUTPUT [BINARIES]")
    report(Path(sys.argv[1]))
