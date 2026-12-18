#!/bin/bash
# Run at the workspace root with a fresh, disposable destination.
set -euo pipefail
base=$1
engine=$2
probe=scripts/explorer/native-boundaries
output=release
flags=()
profile=(--jobs 8 --release)
opt=(-C opt-level=0)
case "$engine" in
  stage)
    mkdir "$base"
    cp -R "$HOME"/.cargo/registry/src/index.crates.io-*/gpui-0.3.0 "$base/gpui"
    cp -R "$HOME"/.cargo/registry/src/index.crates.io-*/gpui_platform_macos-0.3.0 "$base/mac"
    mkdir "$base/rune"
    source=("$HOME"/.cargo/git/checkouts/rune-*/a8ca769)
    tar -C "$source" --exclude=.git --exclude=target -cf - . | tar -C "$base/rune" -xf -
    for name in gpui rune; do python3 -B "$probe/patch.py" "$base" "$name"; done
    exit ;;
  gpui) paths="\"$base/gpui\",\"$base/mac\""; features=gpui,messaging

    for pkg in gpui gpui-base gpui-component gpui_platform_macos; do
        flags+=(--config "profile.release.package.$pkg.opt-level=1")
    done ;;
  rune|rune-debug) paths="\"$base/rune/crates/rune\""; features=rune
    if [[ $engine == rune-debug ]]; then
        engine=rune
        output=debug
        profile=(--jobs 3)
        opt=()
    fi ;;
  *) exit 2 ;;
esac
cargo "${flags[@]}" --config "paths=[$paths]" rustc "${profile[@]}" --locked --offline -p moonframe-app --no-default-features \
    --features "$features" --example window_agent -- "${opt[@]}" -C linker="$PWD/scripts/explorer/presentation/clang"
cp "target/$output/examples/window_agent" "$base/$engine-parallel"
shasum -a 256 "$base/$engine-parallel"
