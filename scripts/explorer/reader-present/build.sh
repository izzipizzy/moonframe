#!/bin/bash
set -eu
cd "$(dirname "$0")"
shasum -a 256 -c manifest
clang -O2 -Wall -Wextra -Werror -fobjc-arc -framework QuartzCore -framework Foundation -framework Metal -framework CoreGraphics -dynamiclib Probe.m -o Probe.dylib
shasum -a 256 Probe.dylib > compiled
cat compiled
