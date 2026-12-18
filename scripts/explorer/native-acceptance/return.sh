#!/bin/sh
# Private guest stage only. Keep the original probes intact.
set -eu
test "$(sysctl -n hw.model | cut -c1-10)" = VirtualMac
test "$(grep -c '^        ime()$' probe.swift)" = 1
sed '/^        ime()$/a\
        key(36, "us-return")
' probe.swift > return.swift
swiftc -O return.swift -o probe-return
sed 's|"\./probe"|"./probe-return"|' run_native.py > run_return.py
python3 -B run_return.py gpui rune rune-fixed
