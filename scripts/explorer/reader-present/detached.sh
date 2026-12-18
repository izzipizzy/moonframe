#!/bin/bash
set -eu
S=$(cd "$(dirname "$0")" && pwd)
cd "$1"
clang -O2 -Wall -Wextra -Werror -fobjc-arc -framework QuartzCore -framework Foundation -framework Metal "$S/Detached.m" -o Detached
shasum -a 256 Detached package/Probe.dylib
env DYLD_INSERT_LIBRARIES="$PWD/package/Probe.dylib" MF_HARDWARE_PROBE=1 ./Detached 2> detached.trace
grep -c 'hardware code ' detached.trace
