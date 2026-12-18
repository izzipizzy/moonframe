# Charging deferred GPUI rows to the same frame

The [current-clip experiment](gpui-bounds.md) now has a checked variant.
It lives only in [gpui-safe](../scripts/explorer/gpui-safe/). The usual
app, test binary and previous experiment are unchanged. Only the disposable
test executable reads `GPUI_CURRENT`.

## Frame ownership

The live [node guard](../crates/moonframe/src/render.rs#L757) increments
before drawing. Node 50,000 draws the warning, and later nodes draw empty
elements. The [reservation](../scripts/explorer/gpui-safe/current.rs#L32)
checks every buffered row and descendant against the same counter. It
charges the full subtree once, even if some rows will be clipped. Failure
leaves the counter unchanged so eager drawing hits the original warning.
A separate cap of 2,048 nodes per list limits how much the experiment
will copy. Text and message sizes can still vary independently.

The canvas owns a clone of the checked rows, starting index and heights.
Reusing a list ID cannot substitute new nodes in prepaint. The local
painter starts at `MAX_DRAWN - 1 - reserved`, so its ordinary guard
allows exactly the reserved number of nodes. The test asserts it never
reaches the warning and leaves no focus keys, key layers, animation,
live redraws or list requests. List scroll placement, refill, leaving
planning and content extent stay in the original traversal.

The [hook](../scripts/explorer/gpui-safe/candidate.patch) uses the list
planner's transition result, including a departing row even when it is
the last animated row. The allowed set is plain stacks, text without
syntax, static icons, dividers and spacers. A root key is allowed.
Nested keys, state, keys for focus, pointer handlers, draggable regions,
outside clicks, scrolling, measurement and other node types force eager
construction. Inspection, previews, kept views, lifting over host layers,
active reveal and anchor contexts also opt out. Only unit zoom and
positive integral fixed row heights qualify. The main painter still
clears prior scroll targets and end requests on plain stack paths.

## Safety controls

Both modes passed the two reservation tests, the real two-inbox replay
and [four additional headless GPUI tests](../scripts/explorer/gpui-safe/list_safe.rs).
The [observations](../scripts/explorer/gpui-safe/fallback.csv) give the last
draw for each case. Each draw was checked.

- A 100-point clip on 20-point rows built five of 64 native rows. One
  nested key, named state, scrolling column or input in row 64 instead
  drew all 64, as did variable heights and a 2,144-node buffer. Clicking
  row one still sent its message once.
- Row 40's descendant took focus after scrolling to it. Back at row one,
  the right arrow still reached that descendant once. Both draws used
  the eager path.
- With a ten-second slide rule on row two, the list stayed eager before
  and after removal. Its old row remained at the original position and
  row three had not jumped to its final position.

The [stress fixture](../scripts/explorer/gpui-safe/stress.csv) mounts
one module 27 times. Each list has 64 rows of 31 nodes, with room for
just one visible row. The candidate deferred 25 lists (49,600 reserved
row nodes), then drew the 26th eagerly. Both modes hit the diagnostic
at `shell/25/@pane/11/4` and never reached list 27. The check compares
the paths emitted by the actual node guard across both runs.

## Two real inboxes

The [paired runner](../scripts/explorer/gpui-bounds/measure.py) uses the
same binary in alternating processes, reversing order in the second batch.
The [raw samples](../scripts/explorer/gpui-safe/raw.csv) retain sample
zero in each batch. The table excludes those warmups and reports wall
milliseconds, median / nearest-rank p95 over 30 pairs. Each drawn step includes
prepaint, paint and executor drain in a headless window. GPU presentation
and the compositor are outside this measurement.

| Step | Eager | Checked | Native rows per pane, eager → checked |
| --- | ---: | ---: | ---: |
| Initial right delivery | 7.7295 / 8.2874 | 3.5223 / 3.8035 | 64 → 6 |
| Stale drain | 0.0042 / 0.0051 | 0.0037 / 0.0048 | 0 → 0 |
| Right prepends two | 4.0280 / 4.5906 | 2.3251 / 2.5878 | 39 → 7 |
| Left prepends one | 3.9796 / 4.7396 | 2.2105 / 2.5927 | 39 → 7 |
| Forced refresh | 2.4945 / 2.7955 | 0.8018 / 0.9363 | 39 → 7 |

The checked path won all 30 pairs on each painted step. On the right
update, median layout request dropped from 1.6033 to 0.2671 ms and
paint from 0.3912 to 0.0938 ms. Prepaint rose from 0.3359 to 0.4685 ms.
Each delivery ran one Luau view. Refresh ran none. Stale drain drew no
scene and built no native rows.

The [geometry checks](../scripts/explorer/gpui-safe/geometry.csv) keep 39
typed rows per pane. On the first growth to 640 points, both modes exposed
10 left and 11 right avatar identities with the expected revision colors
and positions. Shrinking the container to 384 points showed six and seven.
Expanding it again with the window unchanged restored 10 and 11 before
the retry. Native construction in the candidate was 11, seven and 11 per
pane. No new reads were needed. A click in the exposed tenth right row
transferred focus and selected thread 50011, leaving 50004 on the left.

## Why this stays isolated

The copied trees have a real cost and payloads can be large. A shared
immutable row source could remove that copy. Prepaint still borrows live
style and theme data and uses a temporary motion context. The replay
does not establish complete accessibility, hover, tooltip, hit-map or
pixel parity. It does not solve refill after a jump outside the buffered
window. No app option or environment switch enables this in production.

## Reproduce

Run at the repo root. The builder extracts the same `1bd67ce6` baseline
as the previous experiment and applies the original frame, growth and
selection probes plus the checked renderer and fallback tests. Keep the
archive through the run. The binary loads components relative to it.
Machine used here was an Apple M4 Max, macOS 27.0.1 (26A434), rustc
1.100.1. Test executable SHA-256
`9a5ebd65546fc3eabfdaf6a409d3fe51f551f48201862c568464b7e855a547b9`.

```sh
set -eu
d=$(mktemp -d)
p=scripts/explorer/gpui-safe
sh "$p/build.sh" "$d"
sh "$p/check.sh" "$d"
python3 -B scripts/explorer/gpui-bounds/measure.py "$d" "$d/gpui"
for sample in fallback stress geometry; do
    cmp "$p/$sample.csv" "$d/$sample.csv"
done
python3 -B scripts/explorer/gpui-bounds/measure.py "$p"
```
