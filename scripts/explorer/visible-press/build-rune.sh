#!/bin/bash
# Keep the dependency and native search paths for the standalone upstream tests.
set -euo pipefail
root=$1
cargo --config profile.dev.package.rune.opt-level=0 --config profile.dev.package.rune-kit.opt-level=0 \
    --config "paths=[\"$root/rune/crates/rune\",\"$root/consumer\"]" \
    rustc --jobs 3 --locked --offline -p moonframe-app --no-default-features --features rune \
    --message-format=json-render-diagnostics --example window_agent -- \
    -C linker="$PWD/scripts/explorer/presentation/clang" > "$root/artifacts.jsonl"
cp target/debug/examples/window_agent "$root/rune-parallel"
shasum -a 256 "$root/rune-parallel"
