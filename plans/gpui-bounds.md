# Building GPUI rows from the current clip

Both inboxes kept 39 typed rows per pane. Constructing just the seven
intersecting native rows in **both** panes roughly halved the median
headless update time. The candidate preserved all 10 left and 11 right
avatar markers on the first larger frame. This is a test-only prototype.

## Two real inboxes

Median / nearest-rank p95, wall milliseconds. Each row compares 30 paired
processes after warmup. The candidate was faster in all 30 pairs for each
case shown.

| Step | Eager | Current clip | Native rows per side, eager → current |
| --- | ---: | ---: | ---: |
| Initial right delivery | 7.8553 / 8.7562 | 2.9309 / 3.0520 | 64 → 6 |
| Right prepends two | 4.1400 / 4.7785 | 2.0073 / 2.2719 | 39 → 7 |
| Left prepends one | 4.0700 / 4.6550 | 1.9724 / 2.1798 | 39 → 7 |
| Forced refresh | 2.5515 / 2.8873 | 0.5308 / 0.5976 | 39 → 7 |

Some work moves to prepaint. On the right update, median layout request
fell from 1.6665 to 0.0390 ms, prepaint rose from 0.3423 to 0.4166 ms and
paint fell from 0.3932 to 0.0926 ms. The totals include delivery or refresh
through parking the executor and observing the scene. They measure the
combined effect on construction, layout and paint in the headless GPUI
test, without GPU presentation. Both modes ran one Luau view per delivery,
zero on refresh and no views, rows or paints on stale drain.

The [runner](../scripts/explorer/gpui-bounds/measure.py) runs the same
binary in separate processes, alternating which mode goes first and
reversing that order in the second batch. Each process runs the whole
sequence in one window. The [raw samples](../scripts/explorer/gpui-bounds/raw.csv)
include sample zero of each batch, excluded from statistics. Columns
`left` and `right` count constructed rows. `avatars` counts decoded quads,
including duplicates, from the latest scene. We discarded a preliminary
set that overlapped a concurrent build and repeated the entire run.
Apple M4 Max, macOS 27.0.1 (26A434), rustc 1.100.1. Binary SHA-256
`7d270f0a111654fe1f2668f49d477086806fd737a86c6dc67ef859bcf0071a85`.

## First-frame checks

[Observed markers](../scripts/explorer/gpui-bounds/geometry.csv) are
distinct avatar thread IDs, decoded from paint quads. Each process asserts
the expected IDs, revision colors and vertical centers, pane height, one
scene per step, continued left focus and no additional provider reads.
The runner retains the first observation per mode and checks every repeat.

| Step | Full markers L/R | Current markers L/R | Current native rows L/R |
| --- | ---: | ---: | ---: |
| Window grows from 384 to 640 | 10/11 | 10/11 | 11/11 |
| Container shrinks to 384 | 6/7 | 6/7 | 7/7 |
| Container grows to 640 | 10/11 | 10/11 | 11/11 |
| Refresh at 640 | 10/11 | 10/11 | 11/11 |

The first growth is checked before any explicit refresh. The next two
steps change only the wrapper's maximum height with the window still
640 points tall. The left pane exposes 11 points of its last row and the
right exposes 23. The avatar starts 16 points down. After the retry, a
click on the tenth right row selects thread 50011 and transfers focus,
leaving thread 50004 selected on the left.

The [test](../scripts/explorer/gpui-bounds/verify.patch) also compares
the ordered avatar identities and bounds across updates. The original
replay exercises independent scroll offsets, cursor keys, Enter routing,
selection, stale delivery, reads and settled idle. These assertions sample
the scene and routed effects. They do not establish complete pixel or
hit-map equality.

## Where to decide

The [earlier trim](native-panes.md) used last frame's height while requesting
layout. A taller window exposed seven missing avatars. This
[experiment](../scripts/explorer/gpui-bounds/current.rs) makes the decision
in GPUI prepaint. Neither mode changes the typed window, list request,
row keys, scroll handle, full content height or leaving-row planning.

The candidate installs one canvas inside the full-height content. Its
bounds already include the current scroll offset. For each built row it
adds the zoomed absolute top to the canvas origin and tests the row's
vertical interval against the current content mask. It looks up the list
by owner and ID in the app, draws intersecting nodes with their original
paths, lays out the resulting container at the canvas bounds and prepaints
it there. Paint consumes that same element. No pane needs advance knowledge
of the update, an explicit resize signal or a previous viewport height.

## Boundary

Keep this in a disposable archive. The [hook](../scripts/explorer/gpui-bounds/candidate.patch)
runs after leaving-row planning. It keeps eager construction for leaving
height, keyed transitions, nested keys, stateful controls, scrolling
descendants, unknown node kinds, inspection, previews, variable heights
and other unsupported contexts. The probe asserts that late drawing
produced no focus keys, layers for keys, animation requests, live views
requesting another frame or additional list requests.

Those checks cover only rows drawn. The main painter has already handed
off its frame state. The late painter uses fresh motion and a fresh node
budget. A production path must share the frame limit and guarantee the
same list snapshot through prepaint. A suitable interface would reserve
the subtree budget during the main traversal and pass a frame-scoped row
source with only style resolution and action binding to prepaint. Reject
subtrees needing lifecycle registration before deferring them. Prove
fractional zoom and clipping at row edges, offscreen focus, keyed removal
during animation and style changes before expanding coverage. A jump
outside the typed window still needs the existing request and refill path.

## Reproduce

Run from the repository root with an empty temporary directory.
The [builder](../scripts/explorer/gpui-bounds/build.sh) extracts
`1bd67ce6c422ffa38169ff3c06d0bf4d80d6c0ef`, applies the frame and growth
fixtures, then adds the new checks and renderer to that archive alone.
It uses the checkout's target directory and dev package overrides.

```sh
set -eu
d=$(mktemp -d)
p=scripts/explorer/gpui-bounds
sh "$p/build.sh" "$d"
python3 -B "$p/measure.py" "$d" "$d/gpui"
cmp "$p/geometry.csv" "$d/geometry.csv"
python3 -B "$p/measure.py" "$p"
```
