set -eo pipefail
w=$1
mkdir "$w/cache"
cp -cR target/window16/src target/window16/upstream "$w/"
cp -cR target/release "$w/cache/"
echo "paths = [\"$w/upstream/crates/rune\"]" > "$w/local.toml"
(cd "$w"; head -7 "$OLDPWD/target/window16/source.sha256" | shasum -a 256 -c -)
python3 -IB scripts/explorer/drain-identity/instrument.py "$w"
