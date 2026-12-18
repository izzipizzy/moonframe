#!/bin/bash
set -euo pipefail
scratch=$1
engine=$2
case $engine in
  gpui) paths="[\"$scratch/gpui\"]"; module=moonframe/src/e2e
    flags=(-p moonframe --no-default-features --features markdown,alacritty,docs,messaging,studio)
    packages=(gpui gpui-base gpui-component gpui_platform_apple gpui_platform_macos);;
  rune) paths="[\"$scratch/rune/crates/rune\",\"$scratch/consumer\"]"; module=moonframe-rune/src/tests
    flags=(-p moonframe-rune); packages=(rune rune-kit);;
  *) exit 2;;
esac
cp "$(dirname "$0")/$engine.rs" "$scratch/moon/crates/$module/geometry.rs"
export CARGO_TARGET_DIR="$PWD/target"
cd "$scratch/moon"
extra=()
for name in "${packages[@]}"; do
    extra+=(--config "profile.dev.package.$name.opt-level=0")
done
cargo "${extra[@]}" --config "paths=$paths" test --jobs 3 --locked --offline "${flags[@]}" --lib --no-run

