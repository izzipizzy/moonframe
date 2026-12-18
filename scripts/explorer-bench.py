"""Measure the real files provider, independently of Luau and the compositor."""

import json
import os
from pathlib import Path
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import perf_counter


def sample(script, root):
    start = perf_counter()
    output = subprocess.check_output(
        ["bash", script],
        env=dict(os.environ, MOONFRAME_FILES=str(root)),
        input=b"",
        timeout=15,
    )
    elapsed = (perf_counter() - start) * 1000
    names = [item["name"] for item in json.loads(output)["dirs"][""]]
    assert names == sorted(path.name for path in root.iterdir())
    return elapsed


if __name__ == "__main__":
    default = Path(__file__).resolve().parents[1] / "app/providers/files/files.sh"
    scripts = sys.argv[1:] or [default]
    with TemporaryDirectory() as temp:
        root = Path(temp)
        for i in range(500):
            (root / f"file-{i:03d}.rs").touch()
        timings = {script: [] for script in scripts}
        for _ in range(9):
            for script in scripts:
                timings[script].append(sample(script, root))
        for script, samples in timings.items():
            print(f"{script} 500 entries, median {median(samples):.2f} ms")
