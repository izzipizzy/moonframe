# Same-owner layout inspection

`command = "inspect-layout"` uses the existing inspector and its requester-only
`app/inspect` topic. A layout pick must keep the opened reader and draft
private. General `inspect` can write the selection report to disk on GPUI,
so the two commands intentionally have separate completion paths.

The requester first receives `{ asker, picking = true }`. A successful
terminal value has exactly these fields, shown here with synthetic data.

```luau
{
    asker = "shell",
    picking = false,
    picked = true,
    mod = "shell",
    target = { action = "studio.select", id = "second" },
}
```

Escape, a miss and a rejected hit all give
`{ asker, picking = false, picked = false }`. The app delivers the event only
to the subscribing requester. The target names a row for inspection. It
cannot dispatch the row's message or authorize a later edit.

## What the renderer and core verify

- GPUI uses the existing clipped picker and the selected crumb's original
  action stamp. The layout branch returns before capture, report generation,
  card confirmation and file handling. It leaves any earlier selection file
  alone. See [picking.rs](../crates/moonframe/src/app/picking.rs#L35).
- Rune reads the visible hit in the window's mounted root at release, under
  the input layer. Once the layer is gone it checks the topmost hit again
  with transparent elements excluded. Both hits must agree on the stamped
  action. This rejects a redraw during the wait even if the same ID returns.
  A missing keyed root or a floating target outside that root can give a
  miss. See [inspect.rs](../crates/moonframe-rune/src/inspect.rs#L142).
- [Workspace::finish_layout_pick](../crates/moonframe-core/src/workspace/explain.rs#L109)
  requires the exact requesting owner, its current draw revision, a unique
  local message in the read-only catalog and a public layout on the unique
  current node. A private decision stays private even with a separate
  CapturePicker armed. There is no fallback to text, row order or report
  parsing. The catalog and node search run on completion only. This is
  geometry-based inspection, with no pixel-level visibility claim.

## Verification

Both headless renderers load the [same Luau fixture](../crates/moonframe-core/fixtures/inspect-layout.luau)
and click through the actual command and descendant. An armed capture
receiver fails the test if called. This is automated evidence with synthetic
data. No human review or interactive desktop run was performed here.

| Final log | Passed | Checks |
| --- | ---: | --- |
| [Core](../scripts/explorer/raw/unified-pick/core-02.log) | 6 | Exact reply shape, isolated shell and peer, stale, private, duplicate, missing and unforgeable app topic |
| [GPUI](../scripts/explorer/raw/unified-pick/gpui-01.log) | 6 | Real descendant, no selection or capture dispatch, previous file preserved, stale hover and Escape, general inspector and capture |
| [Rune](../scripts/explorer/raw/unified-pick/rune-02.log) | 4 | Real descendant, no selection or capture dispatch, stale release, general inspector and capture |

The [first Rune run](../scripts/explorer/raw/unified-pick/rune-01.log) failed
both new tests. The test runtime lacked the production poll callback that
settles a pending pick. Installing it in both tests fixed the harness.
The [first core run](../scripts/explorer/raw/unified-pick/core-01.log)
ran five tests. The second used the actual topic isolation test name.
The scoped Rust format check passed with no output.

## Reproduction

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
/Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name pick-core -- timeout 270 cargo test --locked --offline -j2 -p moonframe-core --lib -- pick_report::tests tests::topics::the_apps_own_topics_reach_only_their_mod_and_no_mod_forges_them --nocapture --test-threads=1
/Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name pick-gpui -- timeout 270 cargo test --locked --offline -j2 -p moonframe --no-default-features --features markdown,alacritty,docs,messaging,studio --lib -- e2e::inspect_context:: e2e::component_capture:: --nocapture --test-threads=1
/Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name pick-rune -- timeout 270 cargo test --locked --offline -j2 -p moonframe-rune --lib -- tests::component_capture:: tests::inspect_picks_what_is_under_the_click_and_tells_the_mod --nocapture --test-threads=1
```
