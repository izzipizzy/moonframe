#!/bin/bash
set -eu
base=$1
here=$(cd "$(dirname "$0")" && pwd)
cp "$here/capture.py" "$base/capture"
chmod +x "$base/capture"
export RUSTC_WRAPPER="$base/capture"
export GP_CAPTURE="$base/args.json"
python3 "$here/../listener-press/stage.py" "$base"
bash "$here/../listener-press/build.sh" "$base"
