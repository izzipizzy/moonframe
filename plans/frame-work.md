# What a one-inbox update draws

We instrumented the [GPUI](../crates/moonframe/src/e2e/inbox.rs) and
[Rune](../crates/moonframe-rune/src/tests/inbox.rs) headless tests at
`1b1253bf6a57606846d14ad346de9bb916060a6b`. Both use two 100,000-row
providers. Both inboxes are scrolled and have a selection. Focus is on the right. The right
winner prepends two rows, then the left prepends one. The other owner
retains its revision. Every visible avatar on the changed side changes
color in GPUI, and every preview on that side changes length in Rune.
Neither fixture opts into conversation row reuse. This tests incremental
delivery to an existing window, independently of the [checked row](checked-rows.md)
optimization. The windows, content, fonts and observers differ between
hosts. Compare cases within each host.

## Results

**One owner ran its Luau view per winner, yet substantial renderer work
remained even on a forced redraw with zero Luau views.** GPUI spent more
time requesting layout than painting the main subtree. In Rune, the
unchanged commit spent most of its time building the native view. For
these fixtures, investigate repeated native element construction before
optimizing paint. The measurements cannot apportion that work between
the two owners or establish whether caching one pane would be worthwhile.

Median / nearest-rank p95 wall milliseconds. Each column is summarized
independently. [GPUI samples](../scripts/explorer/frames/raw/gpui.csv)
and [Rune samples](../scripts/explorer/frames/raw/rune.csv) include counts.

| GPUI | Total | Request | Gap | Prepaint | Paint |
| --- | ---: | ---: | ---: | ---: | ---: |
| Initial right | 8.3695 / 8.8903 | 3.3505 / 3.6302 | 0.7041 / 0.7690 | 0.7275 / 0.9217 | 0.7363 / 0.9086 |
| Stale | 0.0046 / 0.0053 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Right | 4.3651 / 4.7713 | 1.7702 / 2.0132 | 0.0636 / 0.0776 | 0.3858 / 0.4545 | 0.4080 / 0.4389 |
| Left | 4.3576 / 4.9489 | 1.7347 / 2.0627 | 0.0611 / 0.0824 | 0.3641 / 0.4377 | 0.3980 / 0.4828 |
| Refresh | 2.5927 / 3.0324 | 1.6266 / 1.9036 | 0.0125 / 0.0240 | 0.3433 / 0.4068 | 0.3964 / 0.4231 |

Each winner and refresh produced one paint and one observed scene.
The test decoded avatar quads on both sides, validated positions and
revisions, and checked focus and independent source reads. Multiple
quads can identify one avatar. The stale drain left the previous scene
intact. After further keyboard and click checks, advancing the executor
one second produced no new reads, views or scenes and there were no
next-frame callbacks. The fixture disables scrollbar idle hold.

| Rune | Total | Native view | Commit | Layout | Paint |
| --- | ---: | ---: | ---: | ---: | ---: |
| Initial both | 8.5585 / 9.0016 | 1.5070 / 1.6110 | 3.4811 / 3.7768 | 1.2165 / 1.3648 | 0.3900 / 0.4159 |
| Right | 2.7754 / 3.0541 | 0.7816 / 0.8732 | 1.2897 / 1.5118 | 0.1730 / 0.1852 | 0.1426 / 0.1630 |
| Left | 2.7444 / 3.0560 | 0.7863 / 0.8655 | 1.3312 / 1.5036 | 0.1714 / 0.1950 | 0.1349 / 0.1526 |
| Invalidate | 1.1824 / 1.3220 | 0.7681 / 0.8040 | 1.0286 / 1.1477 | 0.0015 / 0.0021 | 0.1229 / 0.1354 |
| Clean step | 0.1427 / 0.1600 | 0 / 0 | 0 / 0 | 0 / 0 | 0.1175 / 0.1288 |

Rune committed once per winner and once after explicit invalidation.
Visible thread names and bounds stayed fixed while preview glyph counts
tracked the new revisions. Focus, selection, scroll offsets and queued
effects survived. Subsequent empty polls requested no work. The additional
clean step had no commit, shaping or layout, yet built 299 instances.
**Animation was still active** on every measured clean step. This is
a frame with unchanged data, not evidence of a wake in an idle window.
No OS event loop ran.

## What was timed

* **GPUI** starts just before draining a held notification or calling
  `Window::refresh` and ends when the test executor parks. This includes
  the deferred scene observer, INFO logging and executor overhead. The
  [test element](../scripts/explorer/frames/gpui.rs) delegates to the main
  view without adding a layout box. Request includes building elements
  and requesting layout. Gap spans request return to prepaint entry,
  including the window's layout computation and other traversal. Prepaint
  can itself lay out list items. Paint times the subtree's paint call.
  None isolates the layout solver. Work outside the wrapped view, including
  deferred drawing, can fall outside these subintervals.
* **Rune** times `Runtime::frame`, excluding the subsequent glyph and
  element checks. We reset and read the pinned Rune revision's
  `rune::take_frame_phases` around each step. Layout covers its scoped
  layout computation and aspect refit loop, excluding subsequent placement.
  Paint covers CPU instance building. View, layout, text, apply and commit
  clocks overlap. Never add these columns. Layout nodes are the last
  layout's tree size, including on a clean step. They cannot tell us how
  many nodes were recomputed. The animation flag is the frame return
  value. A manually stepped frame does not establish a platform wake.
* Both gates release outside the measured interval. Rune drains the stale
  left publication with the right winner. GPUI drains it separately.
  Initial is the right topic's first delivery after the left in GPUI and
  the first step with both feeds ready in Rune. These start at the top of
  the lists, before selection and scrolling. The closer controls for
  steady state are the explicit redraws with the same state after both
  winners. Neither host submits GPU work or measures presentation here.

## Reproduction

Apple M4 Max, macOS 27.0.1 (26A434), rustc 1.100.1. An isolated archive
excludes simultaneous branch edits. Only the [inbox test patch](../scripts/explorer/frames/inbox.patch)
and GPUI test element were applied. The [perf configuration](../scripts/explorer/perf.toml)
optimizes selected packages under the dev test profile. Rune enables
its existing `frame-profile` feature. Timing probes add overhead.
We waited for the coordinated build pause. Other machine activity was
uncontrolled. SHA-256 of the sampled test executables follows.

```text
b5c4f42003a3bf58329bea02d6e272f71f583023a4fe495ebe4d321d8f65ed58  gpui
20e85b1f8850214bece2700fe6f9b1a31ce9949c3813f524dc4c8537ba1c28bf  rune
```

The [runner](../scripts/explorer/frames/measure.py) starts a fresh
process per test, alternates host order and reverses the starting host
in the second batch. Each CSV keeps all 16 samples per batch. Summaries
exclude sample zero from each batch (30 observations per case).

From the repository root with a clean scratch directory, run each
command separately. The build script uses this worktree's target
directory and copies each test executable before the next build.

```sh
d=$(mktemp -d)
f=scripts/explorer/frames
sh "$f/build.sh" "$d" prepare
sh "$f/build.sh" "$d" rune
sh "$f/build.sh" "$d" gpui
python3 -B "$f/measure.py" "$d/raw" "$d"
python3 -B "$f/measure.py" "$f/raw"
```

[The per-pane measurements](native-panes.md) follow both owners through
native construction and trace the remaining Rune animation to idle.
