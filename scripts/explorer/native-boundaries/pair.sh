#!/bin/bash
# Keep one executable for both checks so each uses exactly the same dependency graph.
set -euo pipefail
scratch=$1
engine=$2
log=$3
case "$engine" in
  gpui) binary=moonframe;;
  rune) binary=moonframe_rune;;
  *) exit 2;;
esac
source_path=$(sed -nE 's/^ *Running unittests .* \((.*)\)$/\1/p' "$log" | tail -1)
case "$source_path" in
  */"$binary"-*) ;;
  *) echo "missing $binary test path" >&2; exit 2;;
esac
if [[ $source_path != /* ]]; then
  source_path=$(cd "$scratch/moon" && realpath "$source_path")
fi
exe="$scratch/$binary.test"
cp "$source_path" "$exe"
shasum -a 256 "$exe"
for arm in original clipped; do
    echo "ARM $arm"
    if [[ $arm == original ]]; then unset EXPECT_CLIPPED; else export EXPECT_CLIPPED=1; fi
    "$exe" guard_visibility::one_draw_joins_guard_clip_and_accessibility native_ime_boundary --nocapture --test-threads=1
done
