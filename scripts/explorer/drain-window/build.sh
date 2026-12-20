set -eu
w=target/window16
if [[ "$1" == candidate ]]; then
    patch -d "$w/upstream" -p1 < scripts/explorer/input-drain/rune.patch
fi
python3 -IB scripts/explorer/drain-window/instrument.py "$w/upstream" "$1"
export CARGO_TARGET_DIR="$PWD/target/window16/cache" CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo rustc --config target/window16/local.toml --manifest-path target/window16/src/Cargo.toml --locked --offline -j5 --release -p moonframe-app --no-default-features --features rune --example window_agent -- -C linker="$PWD/scripts/explorer/presentation/clang"
cp "$w/cache/release/examples/window_agent" "$w/$1"
shasum -a 256 "$w/$1"
