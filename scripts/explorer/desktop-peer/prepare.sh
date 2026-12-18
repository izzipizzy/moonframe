#!/bin/bash
# Apply to a disposable copy of the desktop staging directory.
set -eu
d=${1:?private copy of desktop stage}
p=scripts/explorer/desktop-peer
mkdir "$d/app/mods/peer"
cp "$p/peer.luau" "$d/app/mods/peer/main.luau"
cp "$p/peer.swift" "$p/series.py" "$d/"
cd "$d"
# Restore the original pickable list. Only the peer subscribes to the provider.
python3 -B pick_fixture.py
