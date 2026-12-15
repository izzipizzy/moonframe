#!/bin/sh
# Capture one complete draw stream per mode. All modes use the same Luau source.
set -eu
d=${1:?directory with stock and narrow binaries}
out=${2:?output directory}
mkdir -p "$out"
export RUNE_VALIDATE=1
for mode in eager stock narrow; do
    bin=$d/stock
    unset INBOX_LATE
    if [ "$mode" != eager ]; then export INBOX_LATE=1; fi
    if [ "$mode" = narrow ]; then bin=$d/narrow; fi
    for path in slot key; do
        unset INBOX_KEY
        if [ "$path" = key ]; then export INBOX_KEY=1; fi
        log=$out/$mode-$path.txt
        "$bin" --exact tests::inbox::two_inboxes_keep_focus_scroll_and_paint_independent \
            --nocapture > "$log" 2>&1 || { tail -12 "$log"; exit 1; }
        grep -q 'test result: ok. 1 passed' "$log"
        echo "$mode $path $(grep -c '^scene ' "$log") frames"
    done
done
