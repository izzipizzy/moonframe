#!/bin/bash
set -euo pipefail
work=$1
arm=$2
mode=$3
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
flags=(--manifest-path "$work/project/Cargo.toml" --locked --offline -j 8 --target-dir "$work/project/target" --no-default-features)
if [[ $arm = patched ]]; then
    flags+=(--config "paths=[\"$work/gpui\"]")
fi
if [[ $mode = app ]]; then
    cargo rustc "${flags[@]}" -p moonframe --features markdown --example gesture -- -C linker="$PWD/scripts/explorer/presentation/clang"
    cp "$work/project/target/debug/examples/gesture" "$work/$arm"
    shasum -a 256 "$work/$arm"
else
    cargo test "${flags[@]}" -p moonframe --features markdown --lib --no-run
fi
