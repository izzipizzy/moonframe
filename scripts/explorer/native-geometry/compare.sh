#!/bin/bash
# Run the exact same executable and fixture for all three geometry policies.
set -euo pipefail
scratch=$1
engine=$2
case "$engine" in
  gpui) binary=moonframe;;
  rune) binary=moonframe_rune;;
  *) exit 2;;
esac
path=$(sed -nE 's/^ *Executable unittests .* \((.*)\)$/\1/p' "$3" | tail -1)
case "$path" in
    */"$binary"-*) ;;
    *) echo "missing executable" >&2; exit 2;;
esac
if [[ "$path" != /* ]]; then path=$(cd "$scratch/moon" && realpath "$path"); fi
exe="$scratch/$engine.test"
cp "$path" "$exe"
shasum -a 256 "$exe"
cd "$scratch/moon"
arms=(original prior refined)
if [[ "$engine" == rune ]]; then arms+=(affine); fi
for arm in "${arms[@]}"; do
    echo "ARM $arm"
    GEOMETRY=$arm "$exe" geometry::geometry_ --nocapture --test-threads=1
done
