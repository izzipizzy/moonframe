# Rune rows at layout time

The disposable [adapter](../scripts/explorer/rune-bounds/rows.rs) keeps
the normal Luau window and replaces the two native spacers with top and
bottom padding on a Rune growth stack. Its indexed source has one slot
per **buffered** row. A 100,000-row list therefore needs no 100,000-key
pass. Each slot takes its absolute index as a geometry key. The builder
looks up the current typed row by owner, list and local index, rebuilds
its handlers and resolves its style. Moonframe retains responsibility
for semantic prepend anchoring and pending scroll requests.

Rune's pinned [measurement loop](https://github.com/anomalyco/rune/blob/a8ca769b944598e179f33cc6843629b90e6ca831/crates/rune/src/runtime/commit/measure.rs#L116)
can retry layout when a newly measured viewport needs more rows.
[Instant scroll](https://github.com/anomalyco/rune/blob/a8ca769b944598e179f33cc6843629b90e6ca831/crates/rune/src/runtime/scroll/offset.rs#L83)
can also commit again before paint. The [scratch Rune change](../scripts/explorer/rune-bounds/window.patch)
lowers overscan from two viewports per side to a quarter and moves the
refill threshold from 1.75 viewports to the edge. The stock build has
no per-list controls for these constants. A practical upstream experiment
would expose both as one per-list policy and leave other lists alone.

## Work per runtime frame

[Eager samples](../scripts/explorer/rune-bounds/eager/raw.csv) and
[indexed samples](../scripts/explorer/rune-bounds/indexed/raw.csv)
ran back to back on the same machine, eager first. Wall milliseconds
are median / nearest-rank p95, 30 warm observations per case. Rows
count native builds per pane over the entire frame. Both panes retained
39 typed rows. Only the winning provider ran a Luau view.

| Step | Eager ms | Indexed ms | Builds per pane | Commits |
| --- | ---: | ---: | ---: | ---: |
| Right prepends two | 2.3380 / 2.8050 | 1.8665 / 2.2282 | 39 → 20 | 1 → 2 |
| Left prepends one | 2.3767 / 2.8250 | 1.4864 / 1.7810 | 39 → 10 | 1 → 1 |
| Explicit invalidate | 1.0578 / 1.2293 | 0.3700 / 0.4355 | 39 → 10 | 1 → 1 |

The right prepend moved the anchor 128 points. Its extra commit
rebuilt **both panes** before paint, even the unchanged left. The
original single-commit assertion caught this in a discarded attempt.
The final probe counts every commit. Comparing only the first build
would have understated work. Row timers cover a whole slice in the
control and individual callbacks in the candidate. Use the whole
frame for comparisons. These are headless timings with instrumentation.

Both variants retained independent searches, selections, scroll insets,
winning preview glyphs and effect payloads through the replay. In all
64 processes the host reached idle 22 simulated steps after clean,
with no live wake or timer. See [eager continuation](../scripts/explorer/rune-bounds/eager/motion.csv)
and [indexed continuation](../scripts/explorer/rune-bounds/indexed/motion.csv).

## First-frame checks

A separate [test](../scripts/explorer/rune-bounds/bounds.rs) derives all
intersecting rows from the requested offset and a known 64-point pitch.
It compares each row's full rectangle, clipped rectangle, ID, action and
the scroll maximum. Both variants produced [these bounds](../scripts/explorer/rune-bounds/bounds.csv)
and [these clicks](../scripts/explorer/rune-bounds/hit.csv).

| Transition | Offset | Height | Visible IDs | Hit |
| --- | ---: | ---: | --- | --- |
| First frame | 0 | 384 | 1–6 | |
| Instant scroll inside buffer | 523 | 384 | 9–15 | |
| Resize window to 896, cap list at 640 | 523 | 640 | 9–19 | 19 |
| Raise cap in same window | 523 | 896 | 9–23 | 23 |
| Jump to bottom | 6,399,104 | 896 | 99,987–100,000 | 100,000 |

Scroll and both growth checks inspect the first frame. The first row
stays 11 points above the clip. Clicks six or ten points from the lower
edge dispatch exactly one effect to the expected provider. The bottom
request takes a view to publish and a poll to consume. The check runs
on that second frame. A direct native jump outside the Luau buffer
still needs a refill. In the two-inbox replay frames 3 and 9 lack the
jumping pane's destination labels until frames 4 and 10 in both builds.

## The motion differs

[All 45 frames](../scripts/explorer/rune-bounds/scene.csv) agree on
visible text, its rectangles and clips, and CPU instance count. The
[per-instance comparison](../scripts/explorer/rune-bounds/changes.csv)
found 366 differing attributes across frames 4–40. Every difference
was a fill on a 32 × 32 circular avatar. Rectangles, corner radii,
borders, parameters, clips and fades agreed. We omit atlas UVs because
different mounted text can change glyph placement in the atlas.
This checks CPU draw inputs, with no GPU or desktop presentation.

At frame 4 the avatar at (10, 35) already has its final orange color
in the indexed build. The eager build is still interpolating from
green. After the left prepend in frame 17 both builds show intermediate
colors there. The two histories converge by frame 41. Absolute slots
distinguish a distant jump from the prior buffer, but a prepend still
changes which item occupies a slot. Stable semantic identity across
both transitions needs its own test before adopting this path.

## Scope

This changes no shipping code. The experiment assumes fixed pitch,
one unambiguous list per owner and ID, and self-contained row bodies.
The late painter rejects floating layers and problems. It cannot carry
arbitrary view-wide registration across the end of the original view.
A slot key describes position, so it cannot guarantee identity when
items reorder. Rune's [indexed API](https://github.com/anomalyco/rune/blob/a8ca769b944598e179f33cc6843629b90e6ca831/crates/rune/src/el/virtual_rows.rs#L51)
also changes offscreen accessibility and Tab traversal. Search focus
outside the list and visible row clicks do not establish offscreen
editing, selection, drag or animation safety. Keep eager construction
for these cases. A narrower overscan needs continuous scroll tests to
quantify extra commits.

## Reproduce

Use a fresh directory and the pinned Rune checkout in Cargo's cache.
The [build](../scripts/explorer/rune-bounds/build.sh) archives 1bd67ce6
and a8ca769, then uses the same dev test profile, frame clocks and
host idle decision as [rune-idle](rune-idle.md). Cargo warns about the
local Rune path's procwatch dependency. Both builds use `--locked`.

```sh
set -eu
d=$(mktemp -d)
f=scripts/explorer/rune-bounds
sh "$f/paint.sh" "$d"
python3 -B "$f/paint.py" "$d" > "$d/changes.csv"
python3 -B "$f/validate.py" "$d" "$d/validation"
sh "$f/measure.sh" "$d" "$d/results"
python3 -B "$f/report.py" "$d/results"
for v in eager indexed; do
    python3 -B scripts/explorer/rune-idle/report.py "$d/results/$v"
done
```

The measured executable SHA-256 values were
`38a471b5358cf9542edf0210bae42fcf770805203c805908aa3a98247a2ee0f1`
(eager) and
`8d365b2e54c479f46b465985cd12c78198e85f5d7b165396c107e0f4f813fd56`
(indexed).

The paint dump and scene hashes run only with `RUNE_VALIDATE` set.
The timing driver unsets it and runs the original two-inbox workload
with 32 fresh processes per build. It retains sample zero in each of
two batches and excludes those two samples from the summaries.
The original idle report checks continuation records. Its mount
fractions cannot describe the indexed path because late row callbacks
execute outside the mount timer.
