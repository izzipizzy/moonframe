#!/bin/bash
# Apply inside the reserved guest after fresh.py. A temporary process may
# precede Quick Start, so wait for the panel's own bundle identifier.
set -eu
[[ $(sysctl -n hw.model) == VirtualMac* ]] || exit 2
sed -i '' -e 's/if voFront || voRunning { break }/if NSWorkspace.shared.frontmostApplication?.bundleIdentifier == "com.apple.VoiceOverQuickstart" { break }/' -e 's/pause(6.5)/pause(3.5)/' main.swift; swiftc main.swift -o probe; shasum -a 256 main.swift probe; ./probe 0 state
