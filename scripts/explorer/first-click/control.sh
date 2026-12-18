#!/bin/bash
# Apply to a fresh private archive only, preserving the earlier stage.
set -eu
src=target/click-src
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
python3 -B scripts/explorer/startup-phases/instrument.py "$src"
patch -d "$src" -p1 < scripts/explorer/presentation/color-motion.patch
cargo rustc --manifest-path "$src/Cargo.toml" --target-dir "$PWD/target" --locked --offline --release -p moonframe-app --no-default-features --features rune --example window_agent -- -C linker="$PWD/scripts/explorer/presentation/clang"
cp target/release/examples/window_agent target/click16/rune-control
