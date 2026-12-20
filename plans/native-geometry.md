# Scrolled and transformed accessibility geometry

16 December 2026 · 3315d225 plus shared local work · [Probes and patches](../scripts/explorer/native-geometry/) · [Raw evidence](../scripts/explorer/raw/native-geometry/) · [Previous controls](native-boundaries.md)

**GPUI’s fallback click could activate a different button.** Use the visible button rectangle for both reporting and fallback clicks. For Rune, first respect viewport clips in the AccessKit consumer. The separate affine experiment also corrected rotated hit tests on this grid. All changes were in disposable copies. These are renderer and consumer results without macOS, assistive technology, a VM or host input.

## GPUI

A [real test window](../scripts/explorer/native-geometry/gpui.rs) ran a Luau shell at 2×. A 160-point button had 48 visible points beside Neighbor. A 48-point-tall feed below it held four 32-point buttons. The harness sent AccessKit Click by node ID through GPUI’s own handler and separately clicked at each test point. Each message appended a distinct letter to Luau state. These are [actual receipts](../scripts/explorer/raw/native-geometry/gpui-run1.log), grouped where two samples targeted the same node.

| Requested button | Original fallback | Previous patch | [Revised fallback](../scripts/explorer/native-geometry/gpui.patch) |
| --- | --- | --- | --- |
| Target at x = 0…48 | Neighbor | Neighbor | Target |
| Second, bottom half clipped | none | none | Second |
| First, fully above the feed after a 48-point wheel | Neighbor | Neighbor | none |
| Second, top half clipped after wheel | Second | Second | Second |
| Third, fully visible after wheel | Third | Third | Third |

GPUI 0.3.0 `src/element.rs:449` scales reported bounds to device pixels. The previous patch fixed those bounds but left the logical click map unchanged. In `src/window.rs:8069`, if no explicit listener handles the request, the center of that map entry receives mouse down and up. The original center x = 80 lay on Neighbor. The revised entry centers at x = 24. Empty button intersections get no fallback entry. The earlier patch and revision both removed the three clipped scroll hits seen by AccessKit consumer 0.38.0. All eight independent pointer receipts were identical in all three arms. The case leaves explicit listeners, focus behavior and occlusion by overlapping surfaces untested.

## Rune

[The runtime test](../scripts/explorer/native-geometry/rune.rs) placed six keyed buttons in a 144 × 80 point viewport at 2×. At offsets 0, 60, 120 and back to 0 it compared the row found by Rune’s `Runtime::contains` with the ancestor of the deepest AccessKit hit, using the inverse root transform on device points. The five x coordinates were 73, 111, 173, 233 and 269. Each column sampled y from 3 through 395 in steps of 8. Each row below contains 1,000 comparisons per arm, including the repeated zero offset. These are fixed grid counts, unsuitable for estimating user error rates.

| Geometry | Pinned | Previous patch | + Consumer clip | + Rune affine |
| --- | ---: | ---: | ---: | ---: |
| Plain | 105 | 105 | 0 | 0 |
| 1.5× zoom | 260 | 260 | 0 | 0 |
| 1.5× and +0.3 rad on viewport | 607 | 607 | 312 | 0 |
| 1.5× and −0.3 rad on keyed group | 608 | 608 | 313 | 0 |
| Same group omitted from AX tree | 608 | 608 | 313 | 0 |
| Total mismatches | 2,188 | 2,188 | 938 | 0 |

* Rune a8ca769 keeps rows in content coordinates. The previous button and label patch deliberately skipped scroll descendants. Consumer 0.39.2 `src/node.rs:368` descended through `clips_children` viewports. [The consumer candidate](../scripts/explorer/native-geometry/consumer.patch) checks the node-local point against that viewport’s own raw bounds before descending. A missing rectangle imposes no new restriction. This addresses point queries only. Offscreen child frames can still exist.
* Even with that check, rotated screen-aligned bounding boxes produced 548 extra hits and 390 hits on another row. [The experimental Rune diff](../scripts/explorer/native-geometry/affine.patch) applies **after** [the previous Rune patch](../scripts/explorer/native-boundaries/rune.patch). It keeps unturned boxes, converts scroll vectors into their local basis and emits transforms relative to the nearest included ancestor. It includes the transform in the node fingerprint. The experiment handles the measured viewport cases. It needs further checks for non-scroll parent clips, label and synthetic text geometry, nested independently moving turns and animated transform invalidation before adoption. The turned branch bypasses the earlier static rectangle intersection.
* [Live consumer deltas](../scripts/explorer/raw/native-geometry/rune-run3.log) agreed with independently constructed full trees at every sample. Only the viewport changed on each of the 15 scroll steps per arm. Direct keyed Click delivered to visible b0 and offscreen b4 in every arm. Hit testing does not revoke direct action access. Rune used containment as its pointer reference, without injecting mouse events.

## Reproduction and limits

One test process per policy, with a single copied executable per renderer for the final comparison. The original and prior arms select the earlier geometry in the same instrumented builds. No performance comparison was attempted. [Hashes](../scripts/explorer/raw/native-geometry/verified.log) cover original, staged and clean patch applications. The GPUI test was formatted after compilation and verified equal after formatting. [Build logs](../scripts/explorer/raw/native-geometry/) retain Cargo’s Rune procwatch path warning, the [failed no_std instrumentation](../scripts/explorer/raw/native-geometry/rune1.log) and [initial three-case run](../scripts/explorer/raw/native-geometry/rune-run2.log). Only the scratch experiment imports std for the runtime switch. The upstream consumer patch has no such dependency.

From the repository root, replay the [saved measurements](../scripts/explorer/raw/native-geometry/summary.json) offline with Python 3. For a new run use cached pinned crates on macOS. The stage reuses the earlier scratch workspace setup, adds the locked consumers as test dependencies there and checks regenerated candidate diffs byte for byte. The shell commands below write new logs outside the repository.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
geometry_check() { /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- timeout 270 "${@:2}"; }
p=scripts/explorer/native-geometry
geometry_check replay python3 -B "$p/replay.py"
out=$(mktemp -d)
base="$out/study"
geometry_check stage python3 -B "$p/stage.py" "$base" > "$out/stage.log"
for engine in gpui rune; do
  geometry_check "$engine-build" bash "$p/build.sh" "$base" "$engine" > "$out/$engine.log" 2>&1 || break
  geometry_check "$engine-compare" bash "$p/compare.sh" "$base" "$engine" "$out/$engine.log" > "$out/$engine-run.log" 2>&1 || break
done
geometry_check fresh python3 -B "$p/replay.py" "$out/gpui-run.log" "$out/rune-run.log"
```
