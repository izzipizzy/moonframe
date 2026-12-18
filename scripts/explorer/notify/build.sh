# Use a new scratch directory for the unmodified and shipping Rust paths.
set -euo pipefail
work=$1
kit=scripts/explorer
if [[ $2 == prepare ]]; then
    python3 -IB "$kit/reader-display/stage.py" "$work/project"
    test -L "$work/project/crates/moonframe-rune"
    unlink "$work/project/crates/moonframe-rune"
    cp -cR crates/moonframe-rune "$work/project/crates/"
    mkdir "$work/project/target"
    cp -cR target/debug "$work/project/target/"
    exit
fi
case "$2" in before|after) ;; *) exit 2;; esac
test ! -e "$work/$2"
python3 -IB - "$work" "$2" <<'PY'
import gzip, json, sys
from pathlib import Path
root = Path(sys.argv[1]).resolve()
target = root/"project/crates/moonframe-rune/src"
assert target.resolve().is_relative_to(root)
raw = Path("scripts/explorer/raw")
snapshot = "rune-wakes/original.json.gz" if sys.argv[2] == "before" else "notify/shipping.json.gz"
saved = json.loads(gzip.decompress((raw/snapshot).read_bytes()))
for name in ("lib.rs", "windows.rs"):
    (target/name).write_text(saved[name])
PY
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo rustc --config profile.dev.package.moonframe-core.opt-level=3 --locked --offline -j2 \
    --manifest-path "$work/project/Cargo.toml" --target-dir "$work/project/target" \
    -p moonframe-app --no-default-features --features rune --example window_agent \
    -- -C linker="$PWD/scripts/explorer/presentation/clang"
cp "$work/project/target/debug/examples/window_agent" "$work/$2"
shasum -a 256 "$work/$2"
