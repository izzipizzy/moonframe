# The poll Rune still needs

The [instrumented run](rune-wakes.md) identified two identical submissions
after the last color change. The click wakes the first poll so it can drain
provider messages and service application requests. The poll then broadcasts
the workspace generation to everyone, including itself. That second wake
triggered another submission without a new view.

Moonframe now skips the second main-window wake only for a previously touched
main window with animations disabled, no outgoing work on entry or exit,
no further touch during the poll and no other reported change. The poll still
requests a redraw. It advances the shared generation and wakes every sibling.
The normal path remains in place for motion, provider work and mod windows.
The focused Rune suite exercises actual workspace changes, sibling generation,
the target count and the provider path. The [live two-window test](notify-peers.md) now checks delivery in both directions.
See the [matched repeat](notify-repeat.md) for complete click intervals.

## Independent pair comparison

[Per-window counts](../scripts/explorer/raw/notify/windows.csv) ·
[Raw first half](../scripts/explorer/raw/notify/first.jsonl) ·
[Raw second half](../scripts/explorer/raw/notify/second.jsonl) ·
[Figure](../scripts/explorer/figures/wakes.png) ·
[Checksums](../scripts/explorer/raw/notify/SHA256SUMS)

Each row below sums four fresh window pairs. Both versions ran the same Luau
Inbox on the same macOS 27.2 VM. Build order alternated within each speed.
Both windows of a pair started on the same reader arm. All 432 clicks had
the expected color and all 384 warm draws linked to a committed drawable.
Each of 24 intervals starts at the observer callback witnessing the prior
color and ends at the next click post. The final interval runs from the
last witness to the stop request, at least 1.2 s later.

| Metal commits | Motion off, before → after | Motion on, before → after |
| --- | ---: | ---: |
| Between clicks | 189 → 92 | 668 → 699 |
| After final witness | 8 → 4 | 83 → 81 |
| Whole launches | 355 → 241 | 999 → 1,032 |
| At least 500 ms after final witness | 0 → 0 | 0 → 0 |

All four motion-off pairs improved (47 → 23, 47 → 24, 47 → 23, 48 → 22).
That is 51.3% fewer intervening submissions. One final submission remains in
each revised window. Motion-on counts increased in aggregate despite the
guard. These small samples and variable observer windows cannot establish a
motion-on benefit or equivalence. They measure submission counts. Visible
latency and energy remain unknown.

## Reproduce

Run `python3 -IB scripts/explorer/notify/replay.py` from the extracted kit.
It reconstructs the modified driver from the pinned source, checks the payload
manifest against both build logs, checks version and launch order and reuses
the reader-motion replay for the clocks, marker colors and Metal receipts.

For a fresh trial use the same checkout and a fresh scratch directory on
APFS with a warm debug target. Run `bash scripts/explorer/notify/build.sh "$work" prepare`
then repeat with `before` and `after`. Both are development builds with optimized
core, the common reader probe and the pinned Rune dependency. Only the two
adapter files differ between [original](../scripts/explorer/raw/rune-wakes/original.json.gz)
and [revised](../scripts/explorer/raw/notify/shipping.json.gz) snapshots.
The separate wake probe and its wider experimental switch are absent.

Create `$work/window` and run
`python3 -IB scripts/explorer/notify/stage.py "$work/window" "$instant_payload"`
using the [retained motion payload](reader-motion.md) rebuilt to match its
hash. The historical guest transport names are misleading here. Both slots
contain Rune. The file called `gpui` carries the original, `rune` the revised
build. JSON records identify the host and version separately. With the
dedicated guest available, create `$work/live.go` and run
`python3 -IB scripts/explorer/reader-submit/guest_submit.py "$work/window" STEP`
for start, deploy, first, second and finish. The final step restored the
guest session, suspended the machine and released it. Use a fresh evidence
directory for new runs.
