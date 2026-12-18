set -eo pipefail
shasum -a 256 gesture.swift gesture stamps.swift pilot.jsonl > pilot.sha256
cp gesture.swift initial.swift
cp gesture initial-gesture
sed 's/stride(from: 12, to: height-12/stride(from: 140, to: height-12/' initial.swift > gesture.swift
swiftc -O -D PIXEL -parse-as-library gesture.swift stamps.swift -o gesture
shasum -a 256 gesture.swift gesture
