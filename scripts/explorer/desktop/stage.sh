#!/bin/bash
# Run from the repo root. Use a fresh directory containing just gpui and rune.
set -eu
d=${1:?staging directory}
p=scripts/explorer/presentation
b=scripts/explorer/desktop
mkdir -p "$d/app/mods/inbox" "$d/app/providers/gate" "$d/toolbox"
cp crates/moonframe-app/examples/window_agent/main.luau "$d/app/"
cp -R app/components app/style.luau "$d/toolbox/"
cp "$p"/{marker.swift,trace.swift,measure.py,first_pixel.py,inbox.luau,pick_fixture.py} "$d/"
cp "$b/worker.py" "$d/app/providers/gate/"
# Reproduce the exact manifest bytes recorded in the guest build hashes.
cat > "$d/app/providers/gate/provider.toml" <<'TOML'
kind = "process"
command = ["python3", "-B", "worker.py"]
start = "always"
TOML
cp "$b"/{run.py,access.swift,extras.py,native.swift,native.luau} "$d/"
cd "$d"
python3 -B pick_fixture.py
python3 -B - <<'PY'
from pathlib import Path

path = Path("app/mods/inbox/main.luau")
source = path.read_text()
hook = "    update = function(state, msg)"
if source.count(hook) != 1:
    raise ValueError("unexpected inbox")
path.write_text(source.replace(hook, '''    subscribe = { "provider/gate" },
    update = function(state, msg)
        if msg.topic == "provider/gate" then
            local phase = msg.value and msg.value.phase
            if phase == "ready" and not state.started then
                state.started = true
                return state, { { to = "provider:gate", msg = "work" } }
            elseif phase == "complete" then
                return state, { { to = "provider:gate", msg = "ack" } }
            end
        end'''))
PY
