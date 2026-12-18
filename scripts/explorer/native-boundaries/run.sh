#!/bin/bash
set -eu
scratch=$1
case $2 in
  gpui) dep=gpui; flags=(-p moonframe --no-default-features --features markdown,alacritty,docs,messaging,studio);;
  rune) dep=rune/crates/rune; flags=(-p moonframe-rune);;
  *) exit 2;;
esac
export CARGO_TARGET_DIR="$PWD/target"
cd "$scratch/moon"
extra=()
if [[ ${3:-} == fast && $2 == gpui ]]; then
    for name in gpui gpui-base gpui-component gpui_platform_apple gpui_platform_macos; do
        extra+=(--config "profile.dev.package.$name.opt-level=0")
    done
elif [[ ${3:-} == fast && $2 == rune ]]; then
    extra+=(--config profile.dev.package.rune.opt-level=0 --config profile.dev.package.rune-kit.opt-level=0)
fi
cargo "${extra[@]}" --config "paths=[\"$scratch/$dep\"]" test --locked --offline "${flags[@]}" --lib -- guard_visibility::one_draw_joins_guard_clip_and_accessibility native_ime_boundary --nocapture --test-threads=1

