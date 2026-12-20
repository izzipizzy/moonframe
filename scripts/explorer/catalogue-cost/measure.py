"""Run fresh, matched hosts, alternating which executable goes first."""
import argparse
import csv
import os
from pathlib import Path
import subprocess
import sys

parser = argparse.ArgumentParser()
parser.add_argument("root", type=Path)
parser.add_argument("arms", nargs="+")
parser.add_argument("--load", action="store_true")
parser.add_argument("--pairs", type=int, default=20)
args = parser.parse_args()
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["pair", "position", "arm", "components", "open", "reload", "gallery",
                 "catalogue", "repeat", "vm", "load", "compile", "metadata", "preview",
                 "vm2", "load2", "compile2", "metadata2", "preview2"] + (["load1", "load5", "load15"] if args.load else []))
for pair in range(args.pairs):
    arms = args.arms if pair % 2 == 0 else reversed(args.arms)
    for position, arm in enumerate(arms):
        binary, _, workers = arm.partition("-")
        env = dict(os.environ)
        if workers:
            env["MF_WORKERS"] = workers
        loads = os.getloadavg() if args.load else ()
        lines = subprocess.check_output(
            [args.root / binary / "probe", args.root / "before"], text=True, env=env
        ).splitlines()
        data = {}
        for line in lines:
            label, *numbers = line.split(",")
            data.setdefault(label, []).extend(map(int, numbers))
        assert len(data["catalogue"]) == 2 and len(data["total"]) == 4
        phases = data.get("phases", [""] * 10)
        assert len(phases) == 10
        writer.writerow([pair, position, arm, *data["total"], *data["catalogue"], *phases, *loads])
        sys.stdout.flush()
