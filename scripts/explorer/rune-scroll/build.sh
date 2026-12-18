#!/bin/sh
set -eu
dest=${1:?empty directory}
mkdir -p "$dest"
dest=$(cd "$dest" && pwd)
base=$PWD/scripts/explorer/rune-bounds
here=$PWD/scripts/explorer/rune-scroll
src=$dest/src/crates/moonframe-rune/src
export CARGO_TARGET_DIR="$PWD/target" CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
case ${2:?prepare, stock or tight} in
    prepare)
        sh "$base/build.sh" "$dest" prepare
        (cd "$dest/src" && patch -p1 < "$base/paint.patch")
        cd "$src"
        patch -p1 < "$here/adapter.patch"
        echo 'include!("scroll.rs");' >> tests/inbox.rs
        exit ;;
    stock) grep -q 'const OVERSCAN: f32 = 2.0;' "$dest/upstream/crates/rune/src/el/virtual_list.rs" ;;
    tight) (cd "$dest/upstream" && patch -p1 < "$base/window.patch") ;;
    *) exit 2 ;;
esac
cp "$here/scroll.rs" "$src/tests/"
cd "$dest/src"
cargo --config scripts/explorer/perf.toml --config "paths=['$dest/upstream/crates/rune']" \
    test --locked -p moonframe-rune --features rune/frame-profile --lib --no-run \
    --message-format=json-render-diagnostics > "$dest/build.json"
exe=$(jq -r 'select(.profile.test and .executable != null) | .executable' "$dest/build.json" | tail -1)
cp "$exe" "$dest/$2"
shasum -a 256 "$dest/$2"
