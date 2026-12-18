set -euo pipefail
work=$1
name=$2
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
test ! -e "$work/$name"
cargo rustc --config "$work/local.toml" --config profile.dev.package.moonframe-core.opt-level=3 --locked --offline -j 6 \
    --manifest-path "$work/project/Cargo.toml" --target-dir "$work/project/target" \
    -p moonframe-app --no-default-features --features rune --example window_agent \
    -- -C linker="$PWD/scripts/explorer/presentation/clang"
cp "$work/project/target/debug/examples/window_agent" "$work/$name"
shasum -a 256 "$work/$name"
