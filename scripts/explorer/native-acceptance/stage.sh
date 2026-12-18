#!/bin/bash
# Use a private stage containing just the release examples.
set -eu
d=${1:?stage}
s=scripts/explorer/native-acceptance
mkdir -p "$d/app/providers/gate" "$d/toolbox"
cp -R app/components app/style.luau "$d/toolbox/"
cp scripts/explorer/presentation/{measure.py,marker.swift} "$d/"
cp "$s"/{probe.swift,run_native.py} "$d/"
cp "$s/main.luau" "$d/app/"
cp "$s/worker.py" "$d/app/providers/gate/"
cat > "$d/app/providers/gate/provider.toml" <<'TOML'
kind = "process"
command = ["python3", "-B", "worker.py"]
start = "always"
TOML
