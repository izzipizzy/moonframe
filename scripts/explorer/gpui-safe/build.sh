#!/bin/sh
# Build both modes in the same disposable test executable.
set -eu
dest=${1:?supply an empty directory}
mkdir -p "$dest"
dest=$(cd "$dest" && pwd)
p=$PWD/scripts/explorer/gpui-safe
base=$PWD/scripts/explorer/gpui-bounds
export CARGO_TARGET_DIR="$PWD/target" CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
mkdir "$dest/src"
git archive 1bd67ce6c422ffa38169ff3c06d0bf4d80d6c0ef | tar -xf - -C "$dest/src"
cd "$dest/src"
sed '/^--- a\/crates\/moonframe-rune/,$d' scripts/explorer/frames/inbox.patch | patch -p1
cp scripts/explorer/frames/gpui.rs crates/moonframe/src/e2e/inbox/probe.rs
patch -p1 < scripts/explorer/gpui-panes/growth.patch
patch -p1 < "$base/verify.patch"
patch -p1 < "$p/candidate.patch"
cp "$p/current.rs" crates/moonframe/src/render/list/current.rs
cp "$p/list_safe.rs" crates/moonframe/src/e2e/
cargo --config scripts/explorer/perf.toml test --locked -p moonframe --no-default-features \
    --features markdown,alacritty,docs,messaging --lib --no-run \
    --message-format=json-render-diagnostics > "$dest/gpui.json"
exe=$(jq -r 'select(.profile.test and .executable != null) | .executable' "$dest/gpui.json" | tail -1)
cp "$exe" "$dest/gpui"
shasum -a 256 "$dest/gpui"
