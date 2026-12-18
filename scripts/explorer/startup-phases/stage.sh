#!/bin/bash
set -eu
out=target/phase16
src=target/phase-src
mkdir -p "$out"/{toolbox,fixtures}
cp -R "$src/app/components" "$src/app/style.luau" "$out/toolbox/"
cp "$src/scripts/explorer/presentation/"{marker.swift,measure.py} "$out/"
cp "$src/scripts/explorer/native-acceptance/run_native.py" "$out/"
cp scripts/explorer/startup-phases/launch.py "$out/"
cp scripts/explorer/startup-phases/{minimal,click}.luau "$out/fixtures/"
# Only use the immediate observer in separate input probes. Preserve front and point checks.
sed '/try? await Task.sleep(nanoseconds: 300_000_000)/d' "$out/marker.swift" > "$out/immediate.swift"
