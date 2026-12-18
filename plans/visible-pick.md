# Pointing at a private Relay row

Both headless renderers now start the [Relay review](../crates/moonframe/src/e2e/relay_shared.rs#L473)
at a window point. The operator points at (70, 210) on the second row.
After search and selection, it points at (70, 145) on the remaining row
for undo. These points land on text descendants in the synthetic
800 × 600 window. The existing label and accessibility assertions check
the result independently. They do not identify a row for the offer.

## Host route

Enable layout tracking and request a draw. Call `layout_at` synchronously
on the window displaying that draw. Resolve the borrowed hit against the
current workspace and a host grant in the callback. Open the layout session
there. Turn off tracking before normal input resumes.

* [GPUI](../crates/moonframe/src/inspect/aim.rs#L155) uses Inspect Element's
  deepest visible placement and checks the actual parent chain back to
  the stamped row. Presentation children share its stamp. Another
  control or a mount interrupts inheritance. Tracking uses a fresh
  recording sink, without arming click interception or sending a report.
  These are internal host methods with no default UI binding.
* [Rune](../crates/moonframe-rune/src/inspect.rs#L47) calls the runtime's
  `element_at`, joins the exact hit path to rendered geometry and walks
  parent indices to the nearest control. It checks the owner and stops
  on unknown keys, exiting elements and independent controls. Direct
  passive labels carry a [trace marker](visible-integrated.md) so
  recording them does not change their identity. Tracking
  clears prior crumbs and does not install the mod picker layer.
* [Core](../crates/moonframe-core/src/node/layout_hit.rs#L21) stamps an
  owner, checked revision and opaque node address. It validates the
  grant and revision before comparing addresses against the live stack
  tree. It never dereferences a stored address, matches labels or reads
  click messages. A borrowed hit cannot leave the renderer callback.
  A successful hit supplies no permission to operate a row.

The two adapters require the point to be inside the entire unclipped
chain from descendant through row. The point test is repeated against
current geometry, including when a viewport resize leaves the Luau
revision unchanged. A checked revision alone cannot establish visibility.
The host must request a new draw after changing tracking and let pending
layout changes settle before picking. A session opened at that point
continues to use the existing provider's source and consumer checks.

## Evidence

[GPUI log](../scripts/explorer/raw/visible-pick/GPUI.log) and
[Rune log](../scripts/explorer/raw/visible-pick/Rune.log) cover 260, 280
and 320 points with tracing off and on. Each host performs twelve point
hits. The narrow visits open a fresh client for apply and undo. The
wider cases keep the existing denied offer and local control. A separate
blocked socket writer, private search and selection, focus, accessibility,
restored source and idle checks remain in the journey. The GPUI search
field now has a TextInput role in the live tree and none in the preview.

[GPUI](../crates/moonframe/src/e2e/relay.rs#L214) and
[Rune](../crates/moonframe-rune/src/tests/relay.rs#L145) also exercise
a [reorder](../crates/moonframe/src/e2e/relay_shared.rs#L83) before repaint.
The old hit fails even after restoring the original order. A wrong owner,
a detached copy and an empty recording fail. At 218 points of window
height the same point still lies inside a partially visible element.
The layout pick refuses it. Restoring the viewport restores the hit.

The [Rune pilot](../scripts/explorer/raw/visible-pick/rune2.log) resized
the window before measuring untouched idle, adding a frame. The controls
now have their own windows. The [first separate GPUI window](../scripts/explorer/raw/visible-pick/gpui3.log)
had no hit and panicked during cleanup. Using the journey's native
provider and window activation fixed the fixture. Earlier pilots are
retained alongside the final runs.

These are scripted renderer geometry tests. They do not prove human
review, OS pointer delivery, alpha coverage, native screen reader behavior
or display presentation. No VM or pixel capture was used in this run.

## Repeat

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked --offline -j2 -p moonframe --no-default-features --features markdown,alacritty,docs,messaging,studio --lib -- e2e::relay:: --nocapture --test-threads=1
cargo test --locked --offline -j2 -p moonframe-rune --lib -- tests::relay:: --nocapture --test-threads=1
```
