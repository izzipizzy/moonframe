#!/bin/bash
set -eu
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
host=$1
set -- --manifest-path target/phase-src/Cargo.toml --target-dir "$PWD/target" --locked --offline --release -p moonframe-app --no-default-features
case "$host" in
  gpui) cargo build "$@" --features gpui,messaging --example window_agent ;;
  rune) cargo rustc "$@" --features rune --example window_agent -- -C linker="$PWD/scripts/explorer/presentation/clang" ;;
  *) exit 2 ;;
esac
cp target/release/examples/window_agent "target/phase16/$host"
