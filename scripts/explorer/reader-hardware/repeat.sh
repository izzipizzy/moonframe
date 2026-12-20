#!/bin/bash
# Rebuild the historical non-window controls in a fresh directory, without the host payload.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
raw="$here/../raw/reader-hardware"
work="$1"
mkdir "$work"
cd "$work"
run_passive() {
    local label=$1
    env DYLD_INSERT_LIBRARIES="$PWD/Probe.dylib" MF_HARDWARE_PROBE=1 ./Passive "${label#*-}" >"$label.log" 2>&1
    grep 'hardware detached ' "$label.log"
}
for variant in pilot control; do
    for program in Passive Probe; do
        cp "$raw/$program-$variant.m" "$program.m"
    done
    cp "$here/build.sh" ./build.sh
    bash ./build.sh "$PWD" >"build-$variant.log"
    if [[ "$variant" == pilot ]]; then
        run_passive pilot-manual
        run_passive pilot-link
    else
        for run in first-link first-manual second-manual second-link third-link third-manual fourth-manual fourth-link; do
            run_passive "$run"
        done
    fi
done
python3 -IB -c '
from pathlib import Path
import sys
sys.path.insert(0, sys.argv[1])
from report import TRIALS
from timing import parse, tables
runs = [parse(label, Path(label+".log").read_text()) for label in TRIALS]
for name, contents in tables(runs).items():
    with Path(name).open("x") as out:
        out.write(contents)
' "$here"
