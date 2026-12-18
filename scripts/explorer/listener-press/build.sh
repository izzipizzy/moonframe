#!/bin/bash
set -euo pipefail
scratch=$1
flags=()
for name in gpui gpui-base gpui-component gpui_platform_apple gpui_platform_macos; do
    flags+=(--config "profile.dev.package.$name.opt-level=0")
done
cargo "${flags[@]}" --config "paths=[\"$scratch/gpui\"]" test --jobs 3 --locked --offline \
    -p moonframe --no-default-features --features markdown,alacritty,docs,messaging,studio \
    --lib --no-run --message-format=json-render-diagnostics > "$scratch/artifacts.jsonl"
