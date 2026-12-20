set -euo pipefail
guest=$1
out=$2
name=$3
case "$name" in
    pilot*) blocks=-1 ;;
    main) blocks="0 1 2 3 4 5" ;;
    *) exit 2 ;;
esac
[[ "$name" =~ ^[a-z0-9]+$ ]]
python3 -B scripts/explorer/frame-delivery/load.py "$out/$name-load.jsonl" \
    /Applications/Sheprd.app/Contents/MacOS/sheprd machine exec moonframe-cast --timeout 205 --cwd "$guest" -- \
    /bin/bash -ec "set -o noclobber; python3 -B stream.py $blocks > $name.jsonl"
