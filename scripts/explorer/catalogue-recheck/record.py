"""Measure full reloads on pinned binaries, alternating the build that runs first."""
import argparse
import csv
import hashlib
from pathlib import Path
import subprocess

STAGES = ("style_words", "sources", "catalogue", "scopes_demos", "shell",
          "mods_instances", "settle_report", "return")
METRICS = ("registration", "prepare", "apply", "total", *STAGES)
FIELDS = ("block", "arm", "run", "components", *METRICS)


def read(line):
    run, count, *cells = line.split("recheck,", 1)[1].split(",")
    values = {name: int(value) for name, value in (cell.split("=") for cell in cells)}
    if tuple(values) != METRICS or len(cells) != len(values):
        raise ValueError("unexpected recheck fields")
    return int(run), int(count), *values.values()


def record(output, binaries, blocks):
    output.mkdir()
    with (output / "builds.sha256").open("x") as sums:
        for arm, binary in binaries.items():
            print(hashlib.sha256(binary.read_bytes()).hexdigest(), arm, sep="  ", file=sums)
    with (output / "timings.csv").open("x") as file:
        writer = csv.writer(file, lineterminator="\n")
        writer.writerow(FIELDS)
        for block in range(blocks):
            order = list(binaries)
            if block % 2:
                order.reverse()
            for arm in order:
                text = subprocess.check_output([
                    binaries[arm], "--ignored", "--nocapture", "--test-threads=1",
                    "measure_catalogue_recheck",
                ], text=True)
                rows = [read(line) for line in text.splitlines() if "recheck," in line]
                if [row[0] for row in rows] != list(range(16)) or "1 passed" not in text:
                    raise ValueError(f"incomplete sample {block} {arm}")
                writer.writerows((block, arm, *row) for row in rows)
                file.flush()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    parser.add_argument("control", type=Path)
    parser.add_argument("scan", type=Path)
    parser.add_argument("--blocks", type=int, default=4)
    args = parser.parse_args()
    record(args.output, {"control": args.control.resolve(), "scan": args.scan.resolve()}, args.blocks)
