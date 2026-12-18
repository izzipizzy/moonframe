#!/bin/bash
# Run from the repository root with a fresh private source directory.
set -euo pipefail
src=target/memory-src
out=target/memory16
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
arm=$1
set -- --manifest-path "$src/Cargo.toml" --target-dir "$PWD/target" --locked --offline --release -p moonframe-app --no-default-features
case "$arm" in
  stage)
    mkdir "$src" "$out"
    git -C "$(git rev-parse --show-toplevel)" archive 3315d225 | tar -xf - -C "$src"
    mkdir -p "$src/crates/moonframe-core/src/component"
    data="$PWD/scripts/explorer/raw/launch-memory"
    patch -d "$src" -p1 < "$data/combined.patch"
    (cd "$src" && shasum -a 256 -c "$data/source.sha256")
    # The current Rune window always defers demos. Remove only the former test switch.
    sed '/^splice(rune, "let mut workspace/,$d' scripts/explorer/startup-phases/instrument.py > "$src/stamp.py"
    python3 -B "$src/stamp.py" "$src"
    exit ;;
  gpui) cargo build "$@" --features gpui,messaging --example window_agent ;;
  rune) cargo rustc "$@" --features rune --example window_agent -- -C linker="$PWD/scripts/explorer/presentation/clang" ;;
  *) exit 2 ;;
esac
cp target/release/examples/window_agent "$out/$arm-parallel"
shasum -a 256 "$out/$arm-parallel"
