set -euo pipefail
guest=$1
out=$2
batch=$3
case "$batch" in pilot|first|second|third) ;; *) exit 2 ;; esac
python3 -B scripts/explorer/frame-delivery/load.py "$out/$batch-load.jsonl" \
    /Applications/Sheprd.app/Contents/MacOS/sheprd machine exec moonframe-cast --timeout 145 --cwd "$guest" -- \
    /bin/bash -ec "set -o noclobber; python3 -B stream.py $batch > $batch.jsonl"
