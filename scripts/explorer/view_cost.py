"""Alternate release controls at individual replay boundaries. No windows."""
import csv
from pathlib import Path
from subprocess import check_output
import sys

FIXTURE = Path(__file__).resolve().parent / "raw" / "two-inbox.json"
CONTROLS = ("before", "after")
PROBES = ("beforeProbe", "fieldsProbe", "treeProbe", "afterProbe")
MODES = ("full", "isolated", "isolated", "full")


def schedule(builds):
    for batch, mode in enumerate(MODES):
        for sample in range(31):
            # Each build occupies every position equally over the four batches.
            start = (sample + batch) % len(builds)
            for build in builds[start:] + builds[:start]:
                yield build, str(batch), mode, str(sample)


def run(binary, *args):
    output = check_output([binary, *args], text=True, timeout=30)
    return list(csv.DictReader(output.splitlines()))


def collect(folder, experiment):
    if experiment == "explorer":
        for batch, build in enumerate(("before", "after", "after", "before")):
            rows = run(folder / f"explorer-{build}", "view-bench")
            for row in rows:
                yield dict(build=build, batch=batch, **row)
        return
    builds = {"inbox": CONTROLS, "probe": PROBES}[experiment]
    for build, batch, mode, sample in schedule(builds):
        row, = run(folder / f"inbox-{build}", "sample", FIXTURE, mode)
        yield dict(build=build, batch=batch, mode=mode, sample=sample, **row)


if __name__ == "__main__":
    _, directory, name = sys.argv
    writer = None
    for record in collect(Path(directory).resolve(), name):
        if writer is None:
            writer = csv.DictWriter(sys.stdout, record.keys(), lineterminator="\n")
            writer.writeheader()
        writer.writerow(record)
