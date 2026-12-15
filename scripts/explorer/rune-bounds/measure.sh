#!/bin/sh
# Both executables are independent test processes. Exclude validation output.
set -eu
bins=${1:?directory containing eager and indexed}
out=${2:?new results directory}
unset RUNE_VALIDATE
for variant in eager indexed; do
    python3 -B scripts/explorer/rune-idle/measure.py "$bins/$variant" "$out/$variant"
done
