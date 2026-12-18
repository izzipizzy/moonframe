"""Capture the first larger scene and one forced refresh in each mode."""
import csv
import os
from pathlib import Path
import subprocess
import sys

from measure import MODES, SIDES, TEST


def collect(binary):
    env = os.environ.copy()
    env.pop("GPUI_TRIM_SIBLING", None)
    for mode in MODES:
        run = subprocess.run(
            [binary.resolve(), "--exact", TEST, "--nocapture"],
            env=env if mode == "full" else dict(env, GPUI_TRIM_SIBLING="1"),
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=20,
        )
        rows = [line.removeprefix("growth ").split(",") for line in run.stdout.splitlines()
                if line.startswith("growth ")]
        if run.returncode or [r[:2] for r in rows] != [
            [step, owner] for step in ("grow", "retry") for owner in SIDES
        ]:
            raise SystemExit(run.stdout)
        for step, owner, first, expected, observed in rows:
            yield mode, step, owner, first, expected, observed


if __name__ == "__main__":
    records = list(collect(Path(sys.argv[1])))
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(("mode", "step", "owner", "first", "expected", "observed"))
    writer.writerows(records)
