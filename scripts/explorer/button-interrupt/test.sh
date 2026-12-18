#!/bin/bash
set -euo pipefail
result=$1
arm=$2
log=$3
exe=$(sed -nE 's/^.*Executable unittests src\/lib.rs \((.+)\)$/\1/p' "$log")
test -x "$exe"
cp "$exe" "$result/$arm-tests"
shasum -a 256 "$result/$arm-tests"
"$result/$arm-tests" --list e2e::interrupt:: | grep -F 'e2e::interrupt::pointer_interrupt: test'
"$result/$arm-tests" e2e::interrupt:: --nocapture --test-threads=1
