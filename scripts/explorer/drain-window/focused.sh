set -eu
w=target/window16
case "$1" in
    base) grep -q 'drain {} pace' "$w/upstream/crates/rune/src/platform/display_link.rs" ;;
    candidate)
        patch -d "$w/upstream" -p1 < scripts/explorer/input-drain/rune.patch
        python3 -IB scripts/explorer/drain-window/instrument.py "$w/upstream" candidate
        ;;
    *) exit 2 ;;
esac
grep -q 'drain {} press' "$w/upstream/crates/rune/src/runtime/input/action.rs"
grep -q 'drain {} pace' "$w/upstream/crates/rune/src/platform/display_link.rs"
export CARGO_TARGET_DIR="$PWD/target/window16/cache" CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo rustc --config target/window16/local.toml --manifest-path target/window16/src/Cargo.toml --locked --offline -j12 --release -p moonframe-app --no-default-features --features rune --example window_agent -- -C opt-level=1 -C linker="$PWD/scripts/explorer/presentation/clang"
cp "$w/cache/release/examples/window_agent" "$w/$1"
shasum -a 256 "$w/$1"
