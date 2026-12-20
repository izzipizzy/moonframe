"""Compare first-frame geometry, routed effects and both replay streams."""

import csv
import os
from pathlib import Path
import re
import subprocess
import sys


def collect(folder, variant, replay):
    if replay:
        log = (folder / f"{variant}.txt").read_text()
    else:
        run = subprocess.run(
            [folder / variant, "tests::inbox::", "--nocapture", "--test-threads=1"],
            text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            timeout=30, env={**os.environ, "RUNE_VALIDATE": "1"},
        )
        log = run.stdout
    if "test result: ok. 3 passed" not in log:
        raise SystemExit(log)
    return {
        name: [line.split(",") for line in re.findall(rf"\b{name} (.+)", log)]
        for name in ("bounds", "hit", "scene")
    }


def compare(folder, out, replay, baseline):
    out.mkdir(parents=True, exist_ok=True)
    a, b = [collect(folder, v, replay) for v in (baseline, "indexed")]
    for key, header in [
        ("bounds", "case,offset,height,max,start,len,visible,first,y"),
        ("hit", "y,id"),
    ]:
        if not a[key] or a[key] != b[key]:
            raise ValueError((key, a[key], b[key]))
        with (out / f"{key}.csv").open("x") as f:
            f.write(header + "\n")
            csv.writer(f, lineterminator="\n").writerows(a[key])
    changes = []
    with (out / "scene.csv").open("x") as f:
        f.write(f"frame,instances,labels,{baseline}_paint,indexed_paint\n")
        for i, (x, y) in enumerate(zip(a["scene"], b["scene"], strict=True), 1):
            if x[:3] != y[:3] or int(x[0]) != i:
                raise ValueError((x, y))
            if x[3] != y[3]:
                changes.append(i)
            f.write(",".join([*x, y[3]]) + "\n")
    if not a["scene"]:
        raise ValueError("no observations")
    print("paint differences", changes)


if __name__ == "__main__":
    compare(Path(sys.argv[1]).resolve(), Path(sys.argv[2]), "--logs" in sys.argv,
            "stock" if "--stock" in sys.argv else "eager")
