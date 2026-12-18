#!/bin/bash
set -eu
cd "$(dirname "$0")"
out="$1"
opts=(-O2 -Wall -Wextra -Werror -fobjc-arc -framework QuartzCore -framework Foundation -framework Metal -framework CoreGraphics -framework CoreVideo)
clang --version | head -1
sw_vers
sysctl -n hw.model
clang "${opts[@]}" -dynamiclib Probe.m -o "$out/Probe.dylib"
clang "${opts[@]}" Passive.m -o "$out/Passive"
(cd "$out" && shasum -a 256 Passive Probe.dylib)
