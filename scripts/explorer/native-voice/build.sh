#!/bin/bash
set -euo pipefail
root=$1
engine=$2
patches="$PWD/scripts/explorer/native-geometry"
case "$engine" in
  stage)
    cp -R "$HOME"/.cargo/registry/src/index.crates.io-*/gpui-0.3.0 "$root/gpui"
    cp -R "$HOME"/.cargo/registry/src/index.crates.io-*/accesskit_consumer-0.39.2 "$root/consumer"
    mkdir "$root/rune"
    source=("$HOME"/.cargo/git/checkouts/rune-*/a8ca769)
    tar -C "$source" --exclude=.git --exclude=target -cf - . | tar -C "$root/rune" -xf -
    patch -d "$root/gpui" -p1 < "$patches/gpui.patch"
    patch -d "$root/consumer" -p1 < "$patches/consumer.patch"
    patch -d "$root/rune" -p1 < "$patches/../native-boundaries/rune.patch"
    patch -d "$root/rune" -p1 < "$patches/affine.patch"
    cd "$root"
    shasum -a 256 gpui/src/element.rs consumer/src/node.rs rune/crates/rune/src/a11y/{node,tree}.rs
    exit ;;
  gpui) paths="\"$root/gpui\""; features=gpui,messaging
    packages=(gpui gpui-base gpui-component gpui_platform_apple gpui_platform_macos) ;;
  rune) paths="\"$root/rune/crates/rune\",\"$root/consumer\""; features=rune
    packages=(rune rune-kit) ;;
  *) exit 2 ;;
esac
flags=()
for pkg in "${packages[@]}"; do flags+=(--config "profile.dev.package.$pkg.opt-level=0"); done
cargo "${flags[@]}" --config "paths=[$paths]" rustc --jobs 3 --locked --offline -p moonframe-app --no-default-features \
    --features "$features" --example window_agent -- -C linker="$PWD/scripts/explorer/presentation/clang"
cp target/debug/examples/window_agent "$root/$engine-parallel"
shasum -a 256 "$root/$engine-parallel"
