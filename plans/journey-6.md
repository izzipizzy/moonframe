# Rune picked, reviewed and undid a disabled reason

The [original native test](../crates/moonframe-rune/src/tests/command_palette/journey.rs#L283)
passed in the coordinated run. The two inspector clicks succeeded. On the
first draw after apply, **12 of 21 glyph centers hit an ancestor**. Even
the middle glyph missed the text. This extends the [earlier geometry
observation](pick-6.md) with actual Rune hit tests on the production
palette.

## What the client and host did

One 800 × 600 headless Rune window at 1× used dark Spotlight. After typing
`run`, Down and Return, the test pointed at the middle glyph of “Save first”.
It registered a window agent, started Inspect Element and sent pointer down
and up. The [client](../crates/moonframe/src/e2e/palette_client.rs) obtained
the target and display rule from the session and requested “Unavailable: ”.
The [host](../crates/moonframe/src/e2e/palette_review.rs) separately
previewed, approved and published the edit in a disposable project. The
filesystem watcher woke the window. The test repeated that process with
a new agent and a click on “Unavailable: Needs sync” for undo. Neither
proposal exchange added a view evaluation or a Rune commit.

The field retained focus at every sample. Reordering moved B up one row.
The stored index stayed 2, while the cursor and Return binding still named
B. Backspace changed the query to `ru` and reset the index to 1, again B.
Undo showed “Needs sync”. Return on B sent nothing before apply, after
apply and after undo. Down then Return on A left zero parent receipts
while queued, one for A after one frame and still one after settling.

## Where the text could be picked

The [probe](../crates/moonframe-rune/src/tests/command_palette/journey.rs#L78)
uses Rune’s `element_at_with` with the inspector’s transparent-element
setting at every positive-alpha glyph center inside its own clip on the
reason line. The scan extends past the reason’s animated right edge.
Nothing follows the reason on this fixture row. An exact hit requires
the text element’s own path. The first sample follows one watcher or
input frame. Settled samples follow 30 more nominal 60 Hz frames.

| Stage | Width in points | Exact text hits | Ancestor hits |
| --- | ---: | ---: | ---: |
| Initial pick | 53.00 | 9/9 | 0 |
| Apply, first | 56.48 | 9/21 | 12 |
| Apply, settled | 125.00 | 21/21 | 0 |
| Reorder, settled | 138.97 | 21/21 | 0 |
| Backspace, first | 138.97 | 21/21 | 0 |
| Fresh pick, settled | 139.00 | 21/21 | 0 |
| Undo, first | 135.52 | 9/9 | 0 |
| Undo, settled | 67.00 | 9/9 | 0 |

The [raw trace](../scripts/explorer/raw/live/journey-6-rune.csv) records the
same middle point (244.5, 134) missing on apply and hitting after settling.
The original test used settled coordinates for its two real inspector
clicks. Its first-frame samples are instantaneous geometry probes.

## Did the first-frame miss lose the command?

**No.** In a [separate test](../crates/moonframe-rune/src/tests/command_palette/journey.rs#L382)
the host armed a new read-only inspector before the reviewed write.
On the first watcher draw the middle glyph was at (244.50, 134.00)
inside an ancestor of the reason. The test sent pointer down and up
there without advancing another frame. After four simulated frame calls
the new client's `picked` reply identified disabled `demo.choose` / `b`
on `shell/command-palette#demo`. Focus and the `run` query survived.
The parent received no command.

The [first-frame record](../scripts/explorer/raw/live/journey-6-rune-first-pick.csv)
keeps that one click separate from the 21 underlying hit tests. Since
the inspector layer covers the window, the [probe](../crates/moonframe-rune/src/tests/command_palette/journey.rs#L317)
searched the common keyed list beneath it. At width 56.48 pt the same
9 centers hit text and 12 hit an ancestor. Every hit's own recorded key
mapped to B with the correct owner, action and current draw revision
(`current_b`). Only the middle row has a click response. The inspector
resolves after its layer leaves, so this does not identify which element
it used at resolution time. GPU presentation, physical input latency
and screen reader behavior remain unmeasured.

## Watcher regression

In the combined suite one run woke before the test could confirm a full
reload. The old assertion treated the first wake as proof. The slot can
also be busy when the test checks it. The [test helper](../crates/moonframe-rune/src/watch.rs)
now waits for the full reload on the real wake channel with one five-second
deadline, without advancing a frame or changing production polling. The
combined Rune run passed, followed by ten consecutive runs of both journey
tests. The two other component tests use the same wait.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo test --locked -p moonframe-rune --lib command_palette::journey:: -- --nocapture --test-threads=1
```
