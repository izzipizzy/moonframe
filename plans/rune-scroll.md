# Rune can stop with a hole in the list

At wheel frame 84 the list reached offset 3,828. The bottom 116 points
of the viewport had no typed rows. The host could [go idle](../scripts/explorer/rune-scroll/stop.csv)
even though an explicit poll immediately found a pending refill.
A click six points above the bottom missed thread 65. This happened with
eager construction and with both indexed windows.

**Refilling three rows early fixed all eight gaps in this trace.** It
cost eager rendering two more list refills and about 1.05 ms across 208
wheel frames. Changing Rune's native overscan alone fixed none of them.
Keep the indexed experiment out of production for now.

## First visibility and input

The [headless test](../scripts/explorer/rune-scroll/scroll.rs) mounts the
real conversation list with the offline Latest worker and 100,000 threads.
It starts at zero in a 400 × 384 viewport. One phased gesture sends
`wheel_xy` at (180, 192) with 64 steps of 17 points, 40 of 137, then the
same steps in reverse to zero. Each delta gets exactly one runtime frame
at simulated 120 Hz. No seeking, settling or repair poll intervenes.

The [visibility trace](../scripts/explorer/rune-scroll/visible.csv) starts
at the first render. The test integrates the input independently, checks
offset and extent, and enumerates every intersecting 64-point row. It
checks the semantic ID and the clipped name against the first label's
measured inset and height. A missing row can expose a gap without exposing
any of its name. Every expected name inside the typed buffer was present.

| Frame | Offset | Absent row IDs | Missing names | Click target |
| ---: | ---: | --- | --- | ---: |
| 84 | 3828 | 64, 65 | 64, 65 | 65 |
| 92 | 4924 | 82 | 82 | 82 |
| 100 | 6020 | 99, 100 | 99 | 99 |
| 116 | 4924 | 76, 77 | 77 | 77 |
| 124 | 3828 | 59 | | 59 |
| 132 | 2732 | 42 | | 42 |
| 140 | 1636 | 25 | | 25 |
| 175 | 561 | 8 | | 8 |

All five missing names appeared on the next wheel frame. In a separate
[click pass](../scripts/explorer/rune-scroll/click.csv) the test pressed
and released at x=180, y=378 going down or y=6 going up. The same 28 probes
per variant include those eight frames. Each original policy missed eight
effects. Each early policy delivered all 28 exactly once. None dispatched
a stale ID. Each click gets its own processing frame.

Moonframe polls the previous offset. The original trigger waits until the
visible range exceeds the typed buffer. The early trigger checks three more
rows on each side, clipped to the source. It keeps the same 16-row overscan
when requesting a new buffer. At this pitch a 137-point step can expose
three rows. This is no guarantee for larger jumps, accumulated deltas or
short variable-height rows.

## What the extra work costs

[Whole-frame samples](../scripts/explorer/rune-scroll/raw.csv), in ms.
The timer starts before dispatch and ends after `Runtime::frame`, including
poll, commits, retries and CPU paint. It excludes inspection, logging,
the end-of-frame idle query and display presentation. Frame and refill
columns give median / nearest-rank p95. Refill is the subset of frames
where the typed start changed. Total is the median sum of 208 moving frames
per process. Commits and built native rows count all work across those
frames. Every process ran zero full Luau views during movement. The list
still refreshed its rows through `set_list_window`.

| Rows | Refills | Commits | Builds | Frame ms | Refill ms | Total ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Eager | 8 | 8 | 312 | .0689 / .1193 | .8301 / 1.7985 | 24.6377 |
| Eager, early | 10 | 10 | 390 | .0691 / .1290 | .8202 / 1.6785 | 25.6899 |
| Keyed eager | 8 | 8 | 312 | .0658 / .1195 | .7364 / 1.9331 | 23.9047 |
| Keyed eager, early | 10 | 10 | 390 | .0648 / .1341 | .7115 / 1.5242 | 24.7502 |
| Indexed stock | 8 | 67 | 294 | .0494 / .2747 | .3745 / 1.1906 | 24.0422 |
| Indexed stock, early | 10 | 73 | 349 | .0533 / .2952 | .3816 / 1.0370 | 25.5656 |
| Indexed tight | 8 | 75 | 246 | .0255 / .2000 | .2933 / 1.0699 | 15.4870 |
| Indexed tight, early | 10 | 82 | 277 | .0254 / .2361 | .2834 / .8156 | 16.1722 |

With early refill, tight indexing reduced aggregate work compared with
keyed eager while increasing frame p95. Frequent small commits replace
rare large ones. The original positional eager path took 16 post-wheel
frames to reach idle, four with early refill. All semantic variants were
idle on the first explicit release frame. The test checks for live work,
timers and a further poll that would change the tree.

## Motion and anchoring

The [adapter](../scripts/explorer/rune-scroll/adapter.patch) uses the
unique number from each `inbox.open` thread ID for the row and descendant
paths. Indexed keys are checked over the typed buffer each commit. A
version based on buffer start alone would miss an in-place reorder.

A constant virtual stack key [failed at frame 93](../scripts/explorer/rune-scroll/anchor.txt).
The buffer moved from 43 to 60. Rune applied a second adjustment of
−17 × 64 points, landing at 3,973 instead of 5,061. Its
[measurement pass](https://github.com/anomalyco/rune/blob/a8ca769b944598e179f33cc6843629b90e6ca831/crates/rune/src/runtime/commit/measure.rs#L268-L322)
sets the new padding before anchoring the surviving keys by local index.
The diagnostic keys the stack by buffer start, so each changed origin
starts a fresh virtual list. This preserves geometry but can discard
motion, focus and selection in surviving rows.

For each refill policy, [scene hashes](../scripts/explorer/rune-scroll/scene.csv)
match across semantic eager, stock and tight on the first render and all
208 moving frames. Positional eager disagrees with semantic eager in 118
moving frames, or 120 with early refill. All [761 and 765 changes](../scripts/explorer/rune-scroll/changes.csv)
are 32 × 32 avatar fills. Reusing a local slot allows an unrelated thread
to inherit the previous color. The comparison covers visible labels,
geometry and CPU draw attributes except atlas UVs. Static item colors
cannot prove continuity through a real in-flight property change. See
[transition ownership](transition-identity.md) for the broader contract.

## Reproduce

From the repository root with the pinned Rune checkout in Cargo's cache,
use a new directory. The [builder](../scripts/explorer/rune-scroll/build.sh)
reuses [rune-bounds](rune-bounds.md) at Moonframe `1bd67ce6` and Rune
`a8ca769`. It builds locked dev tests with the existing perf overrides,
debug info and incremental builds disabled. The stock binary also runs
both eager controls. Tight changes only the archived Rune constants from
2 / 1.75 viewports to .25 / 0. Cargo warns about the local procwatch path
override. No installed dependency or earlier evidence changes.

```sh
set -eu
d=$(mktemp -d)
f=scripts/explorer/rune-scroll
for stage in prepare stock tight; do
    sh "$f/build.sh" "$d" "$stage"
done
python3 -B "$f/run.py" "$d" "$d/results" validate
python3 -B "$f/compare.py" "$d" > "$d/results/changes.csv"
python3 -B "$f/run.py" "$d" "$d/results" measure
python3 -B "$f/report.py" "$d/results"
```

Round zero is retained and excluded. Eight warm rounds rotate the four
pairs on the same machine, reversing before/early order each round.
Every run starts a fresh process. The raw file includes release frames.
The stop probe interrupts the original trace at frame 84 before the next
wheel event. To reproduce the earlier anchor failure separately, change
the archived stack key to `"buffer"` after prepare and run stock validation.

Measured SHA-256 values were
`c4080ec9961fdf5778f41a5de4d4c9c618221fc5ad19f1f647d76bbb17f7aa71`
(stock) and
`3c3656220b7404cf36731de09395e5a48b4aed2e4e0174c1b99c3cd513d491c5`
(tight).
