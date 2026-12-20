#!/usr/bin/env bash
# Benchmark B6: Sheprd's Pull Requests tab drawn by SwiftUI and by Luau, on
# a simulator, as sheprd-labs/sheprd#1715 measures it. Builds the beta
# optimized, then runs each engine in a fresh launch, alternating, RUNS
# times, and prints the medians. See MoonSwift/Examples/PullRequestsBench.swift.
#
#   scripts/prs-bench.sh [SIMULATOR] [RUNS]
set -euo pipefail

device=${1:-iPhone 17 Pro}
runs=${2:-5}
bundle=dev.moonswift.ios.beta
derived=build/DerivedData
cd "$(dirname "$0")/.."

xcodegen generate --quiet
xcodebuild -project MoonSwift.xcodeproj -scheme MoonSwiftBeta -configuration Release \
    -destination 'generic/platform=iOS Simulator' -derivedDataPath "$derived" \
    CODE_SIGNING_ALLOWED=NO -quiet build
xcrun simctl boot "$device" 2>/dev/null || true
xcrun simctl install "$device" "$derived/Build/Products/Release-iphonesimulator/MoonSwiftBeta.app"

engines=${3:-"uikit swiftui luau luau-churn"}
out=$(mktemp -d /tmp/prs-bench.XXXXXX)
for i in $(seq 1 "$runs"); do
    for engine in $engines; do
        xcrun simctl terminate "$device" "$bundle" 2>/dev/null || true
        data=$(xcrun simctl get_app_container "$device" "$bundle" data)
        rm -f "$data/Documents/prs-bench.json"
        SIMCTL_CHILD_MOONSWIFT_BENCH="prs-$engine" xcrun simctl launch "$device" "$bundle" >/dev/null
        waited=0
        until [ -f "$data/Documents/prs-bench.json" ] || [ "$waited" -ge 90 ]; do
            sleep 1
            waited=$((waited + 1))
        done
        cp "$data/Documents/prs-bench.json" "$out/$engine-$i.json"
        echo "$engine $i: $(cat "$out/$engine-$i.json")"
    done
done
xcrun simctl terminate "$device" "$bundle" 2>/dev/null || true

python3 -I - "$out" $engines <<'EOF'
import json, pathlib, statistics, sys
runs = {}
for path in sorted(pathlib.Path(sys.argv[1]).glob("*.json")):
    run = json.loads(path.read_text())
    runs.setdefault(run["engine"], []).append(run)
engines = [e for e in sys.argv[2:] if e in runs]
metrics = [
    ("firstFrameMs", "Tab open to first frame with rows, ms"),
    ("luauLoadMs", "Luau load, ms"),
    ("hitchMsPerS", "Hitch time while scrolling, ms/s"),
    ("hitches", "Hitched frames per run"),
    ("frames", "Frames per run"),
    ("mainCPUMsPerS", "Main thread CPU while scrolling, ms/s"),
    ("medianFrameMs", "Median frame, ms"),
    ("worstFrameMs", "Worst frame, ms"),
    ("footprintBeforeMB", "Memory before the tab, MB"),
    ("footprintShownMB", "Memory with the tab shown, MB"),
    ("footprintAfterScrollMB", "Memory after scrolling, MB"),
    ("redraws", "Redraws during scroll"),
]
hz = runs[engines[0]][0]["maxFramesPerSecond"]
print(f"\n{len(runs[engines[0]])} runs each, median; {hz:.0f} Hz screen\n")
cols = " | ".join(engines)
sep = " | ".join(["---:"] * len(engines))
has_delta = "uikit" in runs and "luau" in runs
header = f"| Metric | {cols}" + (" | Luau vs UIKit |" if has_delta else " |")
divider = f"| --- | {sep}" + (" | ---: |" if has_delta else " |")
print(header)
print(divider)
for key, title in metrics:
    vals = [statistics.median(r.get(key, 0) for r in runs[e]) for e in engines]
    row = " | ".join(f"{v:.1f}" for v in vals)
    if has_delta:
        u = statistics.median(r.get(key, 0) for r in runs["uikit"])
        l = statistics.median(r.get(key, 0) for r in runs["luau"])
        if u > 0:
            delta = f"{(l - u) / u * 100:+.1f}%"
        elif l == 0:
            delta = "0.0%"
        else:
            delta = f"{l - u:+.1f}"
        print(f"| {title} | {row} | {delta} |")
    else:
        print(f"| {title} | {row} |")
EOF
