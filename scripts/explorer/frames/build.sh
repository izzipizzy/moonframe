#!/bin/sh
# From the repository root, use an empty output directory. Each host can
# be rebuilt separately in the same archive.
set -eu
dest=${1:?supply a scratch directory}
host=${2:?supply prepare, gpui or rune}
mkdir -p "$dest"
dest=$(cd "$dest" && pwd)
frames=$PWD/scripts/explorer/frames
export CARGO_TARGET_DIR="$PWD/target" CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
case "$host" in
    prepare)
        mkdir "$dest/src"
        git archive 1b1253bf6a57606846d14ad346de9bb916060a6b | tar -xf - -C "$dest/src"
        cd "$dest/src"
        patch -p1 < "$frames/inbox.patch"
        cp "$frames/gpui.rs" crates/moonframe/src/e2e/inbox/probe.rs
        exit 0 ;;
    gpui) set -- -p moonframe --no-default-features --features markdown,alacritty,docs,messaging ;;
    rune) set -- -p moonframe-rune --features rune/frame-profile ;;
    *) exit 2 ;;
esac
cd "$dest/src"
cargo --config scripts/explorer/perf.toml test --locked "$@" --lib --no-run \
    --message-format=json-render-diagnostics > "$dest/$host.json"
exe=$(jq -r 'select(.profile.test and .executable != null) | .executable' "$dest/$host.json" | tail -1)
cp "$exe" "$dest/$host"
