set -euo pipefail
work="$PWD/target/window16"
src="$work/src"
mkdir "$src" "$work/cache"
cp -cR target/release "$work/cache/"
cp -cR "$1" "$work/upstream"
git archive 3315d225 | tar -xf - -C "$src"
mkdir -p "$src/crates/moonframe-core/src/component"
data="$PWD/scripts/explorer/raw/launch-memory"
patch -d "$src" -p1 < "$data/combined.patch"
(cd "$src" && shasum -a 256 -c "$data/source.sha256")
sed '/^splice(rune, "let mut workspace/,$d' scripts/explorer/startup-phases/instrument.py > "$src/stamp.py"
python3 -B "$src/stamp.py" "$src"
echo "paths = [\"$work/upstream/crates/rune\"]" > "$work/local.toml"

