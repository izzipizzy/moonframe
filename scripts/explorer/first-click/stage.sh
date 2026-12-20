#!/bin/bash
set -eu
p=scripts/explorer/first-click
d=target/click16
mkdir -p "$d/app"
(cd target/phase16 && shasum -a 256 -c ../../scripts/explorer/raw/startup-phases/stage.sha256)
cp -R target/phase16/{gpui,rune,measure.py,run_native.py,toolbox} "$d/"
cp target/phase16/fixtures/click.luau "$d/app/main.luau"
cp "$p"/{run.py,blocks.py} "$d/"
# The marker itself can be the last frame observed before the first click.
# Save its RGB immediately, even if the display then goes quiet.
sed '/point = CGPoint(x: x, y: y + 8)/a\
                _ = trace.record(base, pitch: pitch, point: CGPoint(x: x, y: y + 8),\
                                 green: false, posted: nil, display: us, target: true)
' target/phase16/immediate.swift > "$d/first.swift"
# Observe the late part of the spring, past the earlier gate.
sed 's/display - reached >= 250_000/display - reached >= 650_000/' \
  scripts/explorer/presentation/trace.swift > "$d/trace.swift"
