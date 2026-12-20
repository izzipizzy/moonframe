#!/bin/sh
set -eu
dest=${1:?supply an empty scratch directory}
mkdir -p "$dest"
dest=$(cd "$dest" && pwd)
probe=$PWD/scripts/explorer/rune-idle
here=$PWD/scripts/explorer/rune-bounds
src=crates/moonframe-rune/src
export CARGO_TARGET_DIR="$PWD/target" CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
case ${2:?supply prepare, eager, stock or indexed} in
    prepare)
        mkdir "$dest/src" "$dest/upstream"
        git archive 1bd67ce6c422ffa38169ff3c06d0bf4d80d6c0ef | tar -xf - -C "$dest/src"
        set -- "${CARGO_HOME:-$HOME/.cargo}"/git/checkouts/rune-*/a8ca769
        git -C "$1" archive a8ca769b944598e179f33cc6843629b90e6ca831 | tar -xf - -C "$dest/upstream"
        rune=$dest/upstream/crates/rune
        echo >> "$rune/src/window.rs"
        cat "$probe/host.rs" >> "$rune/src/window.rs"
        printf '\npub use window::inbox_decision;\n' >> "$rune/src/lib.rs"
        cd "$dest/src"
        patch -p1 < "$probe/inbox.patch"
        cp "$probe/probe.rs" crates/moonframe-rune/src/
        patch -p1 < "$here/probe.patch"
        cp "$here/bounds.rs" "$src/tests/"
        exit 0 ;;
    eager) test ! -e "$dest/src/$src/render/rows.rs" ;;
    indexed|stock)
        (cd "$dest/src" && patch -p1 < "$here/adapter.patch")
        if [ "$2" = indexed ]; then
            (cd "$dest/upstream" && patch -p1 < "$here/window.patch")
        fi
        cp "$here/rows.rs" "$dest/src/$src/render/" ;;
    *) exit 2 ;;
esac
cd "$dest/src"
cargo --config scripts/explorer/perf.toml --config "paths=['$dest/upstream/crates/rune']" \
    test --locked -p moonframe-rune --features rune/frame-profile --lib --no-run \
    --message-format=json-render-diagnostics > "$dest/build.json"
exe=$(jq -r 'select(.profile.test and .executable != null) | .executable' "$dest/build.json" | tail -1)
cp "$exe" "$dest/$2"
shasum -a 256 "$dest/$2"
