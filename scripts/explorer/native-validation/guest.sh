#!/bin/bash
# Only inside the reserved moonframe-cast guest's private validation directory.
set -eu
[[ $(sysctl -n hw.model) == VirtualMac* ]] || exit 2
swiftc main.swift -o probe
swiftc -parse-as-library observe.swift -o observe
clang -O2 -dynamiclib -fobjc-arc -framework AppKit Return.m -o Return.dylib
sw_vers
sw_vers -buildVersion
sysctl -n hw.model
shasum -a 256 probe observe Return.dylib gpui-parallel rune-parallel run.py
