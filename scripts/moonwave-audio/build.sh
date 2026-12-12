#!/bin/bash
# Build against an isolated copy of the pinned Sonora workspace. Never write to the checkout.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
revision=4d21c72b718ab13afd9214fccc2d3de1510687b5
out="$here/../../target/moonwave-audio"
src="$out/$revision"
mkdir -p "$out"
if [[ ! -d "$src" ]] || ! cmp -s "$here/output.patch" "$src/.output.patch"; then
    staged=$(mktemp -d "$out/source.XXXXXX")
    trap 'rm -rf "$staged"' EXIT
    git -C "${SONORA_SOURCE:-$HOME/code/sonora}" archive "$revision" | tar -xf - -C "$staged"
    patch -s -d "$staged" -p1 <"$here/output.patch"
    cp "$here/output.patch" "$staged/.output.patch"
    rm -rf "$src"
    mv "$staged" "$src"
fi
cd "$src"
app=crates/moonwave-audio
mkdir -p "$app"
cp "$here/Cargo.toml.in" "$app/Cargo.toml"
rm -rf "$app/src" "$app/tests"
cp -R "$here/src" "$here/tests" "$app/"
export MOONWAVE_MUSIC="$here/../../examples/moonwave/providers/music"
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_TARGET_DIR="$out/target"
case "${1:-build}" in
    check)
        cargo fmt -p moonwave-audio -- --check
        cargo clippy --locked -p moonwave-audio --all-targets --all-features --no-deps -- -D warnings
        cargo test --locked -p moonwave-audio
        ;;
    live)
        guest=$(mktemp -d "$out/live.XXXXXX")
        trap 'rm -rf "$guest"' EXIT
        export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
        export HOME="$guest/moonwave-guest-test"
        mkdir -p "$HOME"
        export XDG_DATA_HOME="$HOME/data" XDG_CACHE_HOME="$HOME/cache" XDG_CONFIG_HOME="$HOME/config"
        cargo test --locked -p moonwave-audio --bin moonwave-audio youtube_music_reaches_receiver_socket -- --ignored
        cargo test --locked -p moonwave-audio --test playback public_sources -- --ignored
        if [[ -n "${MOONWAVE_SERVER_FIXTURE:-}" ]]; then
            cargo test --locked -p moonwave-audio --test playback library_servers -- --ignored
        fi
        ;;
    build)
        cargo build --locked -p moonwave-audio
        mkdir -p "$out/payload/source"
        install -m 755 "$out/target/debug/moonwave-audio" "$out/payload/moonwave-audio"
        cp -R COPYING "$here/"{build.sh,Cargo.toml.in,output.patch,src,tests} "$out/payload/source/"
        echo "Sonora https://github.com/sonorahq/sonora/tree/$revision" > "$out/payload/source/UPSTREAM"
        ;;
    *) echo "usage: $0 [build|check|live]" >&2; exit 2 ;;
esac
