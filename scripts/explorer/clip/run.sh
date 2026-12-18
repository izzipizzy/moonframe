#!/bin/sh
# From the repo root. Use a disposable archive, leaving host source untouched.
set -eu
dest=${1:?supply an empty directory}
mkdir -p "$dest"
dest=$(cd "$dest" && pwd)
root=$PWD
probe=$root/scripts/explorer/gpui-bounds
export CARGO_TARGET_DIR="$root/target" CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
mkdir "$dest/src"
git archive 1bd67ce6c422ffa38169ff3c06d0bf4d80d6c0ef | tar -xf - -C "$dest/src"
cd "$dest/src"
cp "$root/crates/moonframe/src/e2e/inbox.rs" crates/moonframe/src/e2e/
patch -p1 < "$probe/candidate.patch"
cp "$probe/current.rs" crates/moonframe/src/render/list/
patch -p1 < "$root/scripts/explorer/clip/observe.patch"
cargo test --locked -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging \
    --no-run --message-format=json-render-diagnostics >"$dest/build.json"
exe=$(jq -r 'select(.profile.test and .executable != null) | .executable' "$dest/build.json" | tail -1)
printf 'current,full_rows,owner,built,native\n' >"$dest/controls.csv"
unset GPUI_CURRENT
for mode in full current; do
    if [ "$mode" = current ]; then export GPUI_CURRENT=1; fi
    "$exe" --exact e2e::inbox::independent_inbox_frames --nocapture >"$dest/$mode.log" 2>&1 || {
        tail -25 "$dest/$mode.log"
        exit 1
    }
    grep '^clip ' "$dest/$mode.log" | cut -d' ' -f2- >>"$dest/controls.csv"
done
cat "$dest/controls.csv"
