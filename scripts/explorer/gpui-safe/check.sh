#!/bin/sh
# Run the new checks and the instrumented historical two-pane fixture.
set -eu
dest=${1:?supply the build directory}
unset GPUI_CURRENT
echo 'mode,case,built,native,deferred' > "$dest/fallback.csv"
echo 'mode,reached,deferred,eager,diagnostic_path' > "$dest/stress.csv"
for mode in full current; do
    if [ "$mode" = current ]; then export GPUI_CURRENT=1; fi
    log=$dest/$mode.log
    "$dest/gpui" --test-threads=1 --nocapture e2e::list_safe:: render::list::current:: \
        e2e::inbox::independent_inbox_frames > "$log" 2>&1 || {
        tail -60 "$log"
        exit 1
    }
    grep '^test result:' "$log"
    sed -n "s/.*checked /$mode,/p" "$log" >> "$dest/fallback.csv"
    sed -n 's/.*diagnostic \(shell\/.*\)/\1/p' "$log" | sort -u > "$dest/$mode.paths"
    test "$(wc -l < "$dest/$mode.paths")" -eq 1
    counts=$(sed -n 's/.*mounts \([0-9].*\)/\1/p' "$log")
    test -n "$counts"
    echo "$mode,$counts,$(cat "$dest/$mode.paths")" >> "$dest/stress.csv"
done
cmp "$dest/full.paths" "$dest/current.paths"
cat "$dest/fallback.csv" "$dest/stress.csv"
