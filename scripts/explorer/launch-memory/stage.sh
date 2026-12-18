#!/bin/bash
set -eu
d=target/memory16
mkdir "$d/app"
(cd target/phase16 && shasum -a 256 -c ../../scripts/explorer/raw/startup-phases/stage.sha256)
(cd target/click16 && grep -E ' (first|trace)\.swift$' ../../scripts/explorer/raw/first-click/host.sha256 | shasum -a 256 -c -)
cp -R target/phase16/{toolbox,gpui,rune,measure.py,run_native.py} "$d/"
cp target/phase16/fixtures/click.luau "$d/app/main.luau"
cp target/click16/{first.swift,trace.swift} scripts/explorer/launch-memory/run.py "$d/"
