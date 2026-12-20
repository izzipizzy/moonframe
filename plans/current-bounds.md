# How late can Moonframe choose which rows to build?

Keep Luau's buffered rows for navigation and input. Let the host choose
which of those rows need native elements once it knows the current clip.
That separation recovers about half the GPUI update time in this replay.
Rune also saves work, but the amount of content mounted around the clip
changes motion. Both prototypes stay in disposable archives. The lasting
framework changes in this round are regression tests.

## What changed since the failed resize

[The previous experiment](native-panes.md) predicted the clip from the last
frame. It missed seven avatars on growth. A second trap is that the size of
the window can stay constant while a pane grows. Our [GPUI regression](../crates/moonframe/src/e2e/inbox.rs#L487)
holds the window at 860 × 800 and changes the Luau shell's height cap from
384 to 640 and back. Each delivery must draw exactly one scene, retain left
focus and avoid additional reads from either inbox. A click in the exposed
area selects thread 50009 once. Clicking the same point after shrink must
leave both selections and click counts unchanged.

To check sensitivity, in an isolated build we filtered the enumerated rows
in render/list.rs using the old shown range before mapping them to elements.
The first growth then painted left IDs 50000–50006 instead of 50000–50009.
In the [passing control](../scripts/explorer/clip/controls.csv), the same
fixture exercises both eager and deferred construction. Both keep 39 typed
rows per pane. The deferred version constructs 11 per pane on growth and
seven on shrink. The 11-point and 23-point slivers show different numbers
of avatars because each avatar starts 16 points into its row.

[Core tests](viewport-validity.md) independently walk source heights, check
partial rows against a full conversation list and remove a tall keyed row.
A buffered action can remain valid while its hit target is outside the pane.
Host clipping and semantic identity need separate checks.

## Whole steps, including retries

Headless wall milliseconds, median / nearest-rank p95. The baseline is
[1bd67ce6](https://github.com/moonframehq/moonframe/commit/1bd67ce6c422ffa38169ff3c06d0bf4d80d6c0ef).
Compare within a host. The harnesses stop at different points and neither
measures display presentation or Finder. Each cell uses 30 warm processes.

| Host and variant | Right adds two | Left adds one | Forced redraw |
| --- | ---: | ---: | ---: |
| GPUI eager | 4.1400 / 4.7785 | 4.0700 / 4.6550 | 2.5515 / 2.8873 |
| GPUI current clip | 2.0073 / 2.2719 | 1.9724 / 2.1798 | 0.5308 / 0.5976 |
| Rune eager | 2.3380 / 2.8050 | 2.3767 / 2.8250 | 1.0578 / 1.2293 |
| Rune indexed, stock overscan | 2.2248 / 2.4427 | 2.2925 / 2.6181 | 0.9623 / 1.0781 |
| Rune indexed, narrow overscan | 1.8665 / 2.2282 | 1.4864 / 1.7810 | 0.3700 / 0.4355 |

[GPUI](gpui-bounds.md) used alternating paired processes after discarding a
run that overlapped compilation. The [raw timings](../scripts/explorer/gpui-bounds/raw.csv)
include the extra work in prepaint. No GPUI fork was needed.

[Rune](rune-bounds.md) ran eager and narrow back to back. The initial
one-commit assertion rejected the narrow build. We counted every commit
and repeated the measurements. The right update built ten rows per side
twice. The left update built ten once. Both started with 39 typed rows.
The [stock control](../scripts/explorer/rune-bounds/stock/raw.csv) ran
separately afterwards on the same machine. It uses the same indexed
adapter with Rune's original overscan and refill settings. It built 31
rows per pane once for either update, and [settled](../scripts/explorer/rune-bounds/stock/motion.csv)
after 22 more simulated steps. Treat small timing differences between
separate runs cautiously. The row counts identify what changed directly.

## The animation control changed the decision

Across 45 frames the three Rune variants agree on visible labels, text
geometry and instance counts. The [eager versus narrow comparison](../scripts/explorer/rune-bounds/changes.csv)
finds 366 avatar fill differences in frames 4–40. Changing only the
overscan and refill constants between the indexed builds produces a
[different set of 20 differences](../scripts/explorer/rune-bounds/stock/changes.csv)
in frames 5–17, all on 400 × 64 row backgrounds. The
[stock traces](../scripts/explorer/rune-bounds/stock/scene.csv) agree
with narrow again from frame 18. The instance comparison excludes atlas
UVs. Matching final frames and working clicks alone would miss both effects.

1. **Moonframe** should specify which semantic item owns a transition across
   jump, prepend and reorder. Test intermediate colors, focused descendants
   and offscreen actions against that rule. A positional slot is insufficient.
2. **GPUI** should carry the shared traversal budget into the deferred row
   painter and fall back before deferral for lifecycle-dependent subtrees.
   Keep this adapter-side until a concrete missing host API emerges.
3. **Rune** should first separate motion identity from mounted range. Repeat
   the comparison during continuous scrolling before proposing per-list
   controls upstream. The [two-constant patch](../scripts/explorer/rune-bounds/window.patch)
   is a diagnostic. A global change would affect unrelated lists.

See the [control commands](../scripts/explorer/README.md#current-viewport-controls)
and the host journals above to reproduce the samples.

[Motion and continuous scroll](motion-and-scroll.md) follows up with the
three-row Rune refill margin, a shared identity replay and checked GPUI
draw reservations.
