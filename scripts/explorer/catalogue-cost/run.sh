#!/bin/bash
# Run from the repository root with an unused scratch directory.
set -euo pipefail
d=${1:?Pass a fresh directory under target}
s=scripts/explorer/catalogue-cost
rail() {
    local name=$1
    shift
    /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "catalogue-$name" -- timeout 270 "$@"
}
mkdir "$d"
for arm in before serial trial after; do
    case $arm in
        before) flag=--control ;;
        serial) flag=--profile ;;
        trial) flag=--trial ;;
        after) flag= ;;
    esac
    rail "prepare-$arm" python3 -B "$s/prepare.py" "$d/$arm" ${flag:+"$flag"}
    rail "$arm" cargo build --locked --offline --release --manifest-path "$d/$arm/Cargo.toml" \
        --target-dir "$PWD/target" -p moonframe-core --example catalogue_cost
    cp target/release/examples/catalogue_cost "$d/$arm/probe"
done
rail phases python3 -B "$s/measure.py" "$d" serial --pairs 8 > "$d/phases.csv"
rail workers python3 -B "$s/measure.py" "$d" before trial-2 trial-4 trial-6 trial-8 --pairs 8 > "$d/workers.csv"
rail matched python3 -B "$s/measure.py" "$d" before after --pairs 24 > "$d/matched.csv"
rail repeat python3 -B "$s/measure.py" "$d" before after --pairs 24 --load > "$d/repeat.csv"
rail report python3 -B "$s/report.py" "$d"/*.csv
