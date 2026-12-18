"""Run the archived test binaries. Keep correctness and timing in separate processes."""

import os
from pathlib import Path
import subprocess
import sys

MODES = ("eager", "keyed", "stock", "tight")
VARIANTS = MODES + tuple(f"early-{m}" for m in MODES)
HEADERS = {
    "visible": "frame,offset,start,typed,count,first,last,absent_rows,missing_labels",
    "scene": "frame,instances,labels,paint",
    "click": "frame,offset,y,expected,effects",
    "stop": "frame,idle,pending_refill",
    "step": "frame,delta,offset,views,commits,builds,instances,idle,sources,ns",
}


def run(folder, variant, case):
    mode = variant.removeprefix("early-")
    env = {k: v for k, v in os.environ.items() if not k.startswith("RUNE_")}
    env["ROWS"] = mode
    if variant != mode:
        env["RUNE_EARLY"] = "1"
    if case != "time":
        env["RUNE_VALIDATE"] = "1"
    if case == "click":
        env["RUNE_CLICK"] = "1"
    if case == "stop":
        env["RUNE_STOP"] = "84"
    binary = folder / ("tight" if mode == "tight" else "stock")
    path = folder / f"{variant}.{case}"
    with path.open("w") as log:
        result = subprocess.run(
            [binary, "tests::inbox::continuous_scroll", "--exact", "--nocapture"],
            env=env, stdout=log, stderr=subprocess.STDOUT, timeout=30,
        )
    lines = path.read_text().splitlines()
    if result.returncode or not any("test result: ok. 1 passed" in line for line in lines):
        raise RuntimeError(f"{path}\n" + "\n".join(lines[-16:]))
    return lines


def records(lines, name):
    data = [line.removeprefix(name + " ") for line in lines if line.startswith(name + " ")]
    if not data:
        raise ValueError(f"missing {name} records")
    return data


def validate(folder, out):
    tables = {name: [] for name in ("visible", "scene", "click", "stop")}
    for variant in sorted(VARIANTS, key=lambda v: v.endswith("tight")):
        print("checking", variant, flush=True)
        log = run(folder, variant, "motion")
        for name in ("visible", "scene"):
            tables[name].extend(f"{variant},{row}" for row in records(log, name))
        for name in ("click", "stop"):
            if name == "stop" and variant.startswith("early-"):
                continue
            rows = records(run(folder, variant, name), name)
            tables[name].extend(f"{variant},{row}" for row in rows)
    for name, rows in tables.items():
        with (out / f"{name}.csv").open("x") as f:
            print("variant," + HEADERS[name], *rows, sep="\n", file=f)


def measure(folder, out):
    with (out / "raw.csv").open("x") as f:
        print("round,variant," + HEADERS["step"], file=f)
        for batch in range(len(VARIANTS) + 1):
            print("round", batch, flush=True)
            shift = batch % len(MODES)
            pairs = [(m, f"early-{m}") for m in MODES[shift:] + MODES[:shift]]
            order = [v for pair in pairs for v in (pair[::-1] if batch % 2 else pair)]
            for mode in order:
                rows = records(run(folder, mode, "time"), "step")
                for row in rows:
                    print(batch, mode, row, sep=",", file=f)


if __name__ == "__main__":
    directory = Path(sys.argv[1]).resolve()
    output = Path(sys.argv[2])
    output.mkdir(exist_ok=True)
    {"validate": validate, "measure": measure}[sys.argv[3]](directory, output)
