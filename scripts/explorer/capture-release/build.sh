#!/bin/bash
# Operate on the study's private workspace and release cache only.
set -eu
work=$1
host=$2
cache=${3:-$work/project/target}
if [[ -e $work/perf.go && ! -e $work/perf.release ]]; then
  echo "waiting for performance window"
  exit 3
fi
case "$host" in
  core) set -- -p moonframe-core ;;
  gpui) set -- -p moonframe --no-default-features --features markdown,alacritty,docs,messaging,studio ;;
  rune) set -- -p moonframe-rune ;;
  *) exit 2 ;;
esac
export CARGO_INCREMENTAL=0
export RUSTC_WRAPPER="$work/link-wrapper-$host"
export MF_CAPTURE_LINKER="$PWD/scripts/explorer/presentation/clang"
cp scripts/explorer/capture-release/link-wrapper.sh "$RUSTC_WRAPPER"
chmod +x "$RUSTC_WRAPPER"
cargo test --manifest-path "$work/project/Cargo.toml" --target-dir "$cache" \
    --release --locked --offline -j "${JOBS:-12}" "$@" --lib --no-run
