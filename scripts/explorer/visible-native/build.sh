#!/bin/bash
set -euo pipefail
out=$1
host=$2
case "$host" in
    gpui) features=gpui,messaging ;;
    rune) features=rune ;;
    *) exit 2 ;;
esac
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
clang -fobjc-arc -fblocks -c scripts/explorer/visible-native/Mark.m -o "$out/$host.o"
cargo rustc --locked --offline -j2 -p moonframe-app --no-default-features --features "$features" \
    --example window_agent -- -C linker="$PWD/scripts/explorer/presentation/clang" -C link-arg="$out/$host.o"
cp target/debug/examples/window_agent "$out/$host-parallel"
shasum -a 256 "$out/$host-parallel"
