# What GPUI builds in the unchanged inbox

**The unchanged inbox accounted for half of native pane construction.**
Each update ran one Luau view, then GPUI built 39 native rows on each
side. Seven intersected each viewport. Measured within each sample, the
unchanged pane took a median 51.1% of the two mount times on right updates
and 49.7% on left updates (13.3% and 12.9% of total time). A forced
refresh ran zero Luau views and still constructed all 78 rows.

## Full window per pane

Median / nearest-rank p95, wall milliseconds. Items are included in mount.

| Case | Left mount | Left items | Right mount | Right items |
| --- | ---: | ---: | ---: | ---: |
| Right prepends two | 0.5838 / 0.6360 | 0.5723 / 0.6225 | 0.5574 / 0.6285 | 0.5517 / 0.6212 |
| Left prepends one | 0.5649 / 0.6404 | 0.5532 / 0.6273 | 0.5582 / 0.6156 | 0.5512 / 0.6070 |
| Forced refresh | 0.5433 / 0.6055 | 0.5368 / 0.5911 | 0.5380 / 0.5842 | 0.5328 / 0.5767 |

## What if only the unchanged pane skipped buffered rows?

A disposable experiment cut the unchanged pane from 39 native rows to
seven. Its median item time fell to 0.1182 ms on the left during a right
update and 0.0990 ms on the right during a left update. On refresh, both
panes took the shorter path (0.1080 and 0.0991 ms respectively). Fewer
elements also reach layout and paint, so the end-to-end difference
cannot all be credited to construction.

| Case | Full total | Trim total | Trim faster |
| --- | ---: | ---: | ---: |
| Right | 4.3919 / 4.9028 | 3.4754 / 3.8506 | 30 of 30 |
| Left | 4.3874 / 5.0050 | 3.7214 / 4.2015 | 29 of 30 |
| Forced refresh | 2.6387 / 2.9741 | 0.7708 / 1.0460 | 30 of 30 |

All 64 processes passed. Each update and refresh produced one paint and
one observed scene. The stale drain produced no mounts, views or paint.
The probe compared the complete sequence of avatar owners, thread IDs
and bounds with the preceding scene. The fixture checked revision colors,
selection, action IDs, scroll insets, independent reads and right focus,
then exercised Enter and a click back into the left pane. Advancing the
settled test clock one second produced no new scene, reads or views.
The initial right delivery constructed 64 rows per pane before scrolling.
Its predicted range was 14 rows on the right using the initial height
estimate, versus seven on the already laid out left.

## What the timers cover

The [two-inbox test](../crates/moonframe/src/e2e/inbox.rs) runs with the
[frame probe](frame-work.md) and [two nested clocks](../scripts/explorer/gpui-panes/panes.patch).
Each owner has one mount and one list. Each list has 100,000 entries before
the prepends. Neither opts into checked row reuse.

* **Mount** wraps the call to `Painter::slot` from `Node::Mount`. It includes
  constructing the pane's GPUI elements from an existing typed view.
* **Items** wraps one pass over the selected row offsets, including drawing
  each node, building its absolute container and collecting the elements.
  The clock excludes planning and drawing leaving rows. No per-row timer.
* Both run within the main view's request phase, before GPUI requests
  layout on those descendants. Total includes delivery or explicit refresh
  through parking the test executor, including scene observation. These
  clocks overlap. The headless test measures neither GPU work nor display
  presentation.

The full mode constructs all rows in each typed window. The trim mode
uses the test's knowledge of which pane will change. It constructs only
the [predicted range](../crates/moonframe-core/src/node/rows.rs#L60) on
the unchanged side, and on both sides during the forced refresh. It
keeps absolute indices, list height, scroll placement, typed buffers and
provider work intact. The initial right delivery and stale drain use the
same path in both modes. The right, left and refresh steps share one
window within a run, so a later step can inherit effects of earlier ones.

## Why the experiment stays in the archive

[The list](../crates/moonframe/src/render/list.rs) has the previous
viewport height when it builds elements. A resize from 384 to 640 points
can expose four more 64-point rows at the same fractional scroll offset.
A stable provider revision cannot exclude that resize. Departing keyed
rows can also shift the predicted positions, and drawing descendants
registers [focus handlers](../crates/moonframe/src/render/focus_keys.rs).
This fixture keeps both viewports fixed and puts keyboard focus on the
pane. It cannot establish that skipping a focused offscreen control is safe.

The next experiment should separate the provider buffer from the
native range at the point where current bounds and the clamped offset
are known. Check the first frame after growth, a jump to the end, keyed
removal mid-animation and tabbing out of an offscreen input. Keep the
full path for rows with lifecycle work until those checks pass.

## Reproduction

Run from the checkout root. The [builder](../scripts/explorer/gpui-panes/build.sh)
extracts `32ffc78a7f43c304496ec1b40c7fe2ead121c4db` into an empty
directory and applies only the GPUI test changes there. It uses the
checkout's target directory and [dev overrides](../scripts/explorer/perf.toml).
Only run the named test in this disposable build. The probe assumes
exactly the two fixture owners.

```sh
d=$(mktemp -d)
p=scripts/explorer/gpui-panes
sh "$p/build.sh" "$d"
python3 -B "$p/measure.py" "$d/raw.csv" "$d/gpui"
python3 -B "$p/measure.py" "$p/raw.csv"
```

The [runner](../scripts/explorer/gpui-panes/measure.py) uses a fresh
process per mode and sample. It alternates which mode runs first and
reverses the starting order in batch two. The [raw CSV](../scripts/explorer/gpui-panes/raw.csv)
keeps sample zero in both batches. Statistics exclude those warmups,
leaving 30 matched pairs per case. Other machine activity was uncontrolled.

Apple M4 Max, macOS 27.0.1 (26A434), rustc 1.100.1. Both modes use the same binary, SHA-256
`f6b1267ac52e5117a9f128375934e56ef2672800e8c6f20f986fadc778769c36`.

[The growth counterexample](native-panes.md#the-faster-experiment-lost-content)
measures the first larger frame and verifies why the faster approach
stays in the experiment.
