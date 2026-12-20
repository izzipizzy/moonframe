set -eo pipefail
w=$1
export CARGO_TARGET_DIR="$w/cache" CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo rustc --config "$w/local.toml" --manifest-path "$w/src/Cargo.toml" --locked --offline -j12 --release -p moonframe-app --no-default-features --features rune --example window_agent -- -C opt-level=1 -C linker="$PWD/scripts/explorer/presentation/clang"
cp "$w/cache/release/examples/window_agent" "$w/candidate"
shasum -a 256 "$w/candidate"
