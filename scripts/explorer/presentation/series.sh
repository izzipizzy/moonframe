#!/bin/sh
# Two consecutive halves keep the guest command within its timeout.
set -eu
pair() {
    for arm in "$2" "$3"; do
        python3 -B measure.py "$1" "$arm"
    done
}

case "$1" in
    a)
        pair gpui read inspect
        pair rune inspect read
        pair rune read inspect
        pair gpui inspect read
        ;;
    b)
        pair rune read inspect
        pair gpui inspect read
        pair gpui read inspect
        pair rune inspect read
        ;;
    *) exit 2 ;;
esac
