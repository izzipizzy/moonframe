#!/bin/sh
# Run from the checkout root. Only the archive receives the probes.
set -eu
dest=${1:?supply an empty directory}
mkdir -p "$dest"
dest=$(cd "$dest" && pwd)
panes=$PWD/scripts/explorer/gpui-panes
export CARGO_TARGET_DIR="$PWD/target" CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
mkdir "$dest/src"
git archive 32ffc78a7f43c304496ec1b40c7fe2ead121c4db | tar -xf - -C "$dest/src"
cd "$dest/src"
sed '/^--- a\/crates\/moonframe-rune/,$d' scripts/explorer/frames/inbox.patch | patch -p1
cp scripts/explorer/frames/gpui.rs crates/moonframe/src/e2e/inbox/probe.rs
cp "$panes/panes.rs" crates/moonframe/src/panes_probe.rs
patch -p1 < "$panes/panes.patch"
case ${2:-fixed} in
    fixed) ;;
    growth) patch -p1 < "$panes/growth.patch" ;;
    *) echo "expected fixed or growth" >&2; exit 2 ;;
esac
cargo --config scripts/explorer/perf.toml test --locked -p moonframe --no-default-features \
    --features markdown,alacritty,docs,messaging --lib --no-run \
    --message-format=json-render-diagnostics > "$dest/gpui.json"
exe=$(jq -r 'select(.profile.test and .executable != null) | .executable' "$dest/gpui.json" | tail -1)
cp "$exe" "$dest/gpui"
shasum -a 256 "$dest/gpui"
