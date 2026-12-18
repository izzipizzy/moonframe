set -euo pipefail
s=/Applications/Sheprd.app/Contents/MacOS/sheprd
guest=$1
out=$2
name=$3
case "$name" in
    pilot) blocks=-1 ;;
    main) blocks="0 1 2 3 4 5" ;;
    *) exit 2 ;;
esac
python3 -B scripts/explorer/frame-delivery/load.py "$out/$name-load.jsonl" \
    "$s" machine exec moonframe-cast --timeout 190 --cwd "$guest" -- \
    /bin/bash -ec "set -o noclobber; python3 -B probe.py $blocks > $name.jsonl"
