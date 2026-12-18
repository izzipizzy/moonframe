set -euo pipefail
W=$1
P="$HOME/.cargo/git/checkouts/rune-c9b805e9ed8a3730/a8ca769"
test "$(git -C "$P" rev-parse HEAD)" = a8ca769b944598e179f33cc6843629b90e6ca831
python3 -IB scripts/explorer/reader-display/stage.py "$W/project"
test -L "$W/project/crates/moonframe-rune"
unlink "$W/project/crates/moonframe-rune"
cp -cR crates/moonframe-rune "$W/project/crates/"
python3 -IB - "$W" <<'PY'
import gzip, json, sys
from pathlib import Path
root = Path(sys.argv[1])/"project/crates/moonframe-rune/src"
saved = json.loads(gzip.decompress(Path("scripts/explorer/raw/rune-wakes/original.json.gz").read_bytes()))
for name in ("lib.rs","windows.rs"):
    (root/name).write_text(saved[name])
PY
cp -cR "$P" "$W/upstream"
printf 'paths = ["%s/upstream/crates/rune"]\n' "$W" > "$W/local.toml"
mkdir "$W/project/target"
cp -cR target/debug "$W/project/target/"
