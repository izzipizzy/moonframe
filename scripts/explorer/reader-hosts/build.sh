#!/bin/bash
# From the checkout, after copying the debug cache into the disposable target.
set -euo pipefail
work=$1
host=$2
arm=$3
case "$host" in
    gpui) features=gpui,messaging ;;
    rune) features=rune ;;
    *) exit 2 ;;
esac
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
python3 -IB scripts/explorer/reader-hosts/stage.py "$work/project" "$arm"
cargo rustc --config profile.dev.package.moonframe-core.opt-level=3 --locked --offline -j 6 \
    --manifest-path "$work/project/Cargo.toml" --target-dir "$work/project/target" \
    -p moonframe-app --no-default-features --features "$features" --example window_agent \
    -- -C linker="$PWD/scripts/explorer/presentation/clang"
test ! -e "$work/$host-$arm"
cp "$work/project/target/debug/examples/window_agent" "$work/$host-$arm"
shasum -a 256 "$work/$host-$arm"
