#!/bin/sh
# Run with the directory containing the four timed test binaries.
set -eu
cd "$1"
echo 'renderer,build,batch,sample,right_us,left_us'
measure() {
    case "$1" in
        gpui) test=e2e::inbox::independent_inbox_frames ;;
        rune) test=tests::inbox::two_inboxes_keep_focus_scroll_and_paint_independent ;;
    esac
    for sample in 0 1 2 3 4 5; do
        if ! log=$("./$1$2" --exact "$test" --nocapture 2>&1); then
            printf '%s\n' "$log" >&2
            exit 1
        fi
        printf '%s\n' "$log" | awk -v row="$1,$2,$3,$sample" '
            $1=="inbox_timings" && NF==3 { count++; print row "," $2 "," $3 }
            END { if (count!=1) exit 1 }
        '
    done
}
measure gpui Base a
measure rune Base a
measure rune Current a
measure gpui Current a
measure gpui Current b
measure rune Current b
measure rune Base b
measure gpui Base b
