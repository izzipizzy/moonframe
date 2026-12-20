# Rune main and mod windows across a files restart

The [headless test](../crates/moonframe-rune/src/tests/window_restart.rs)
uses Rune pointer input in an 800 × 600 main window and a 300 × 200 mod
window sharing one workspace. Each Luau button opens a different directory
in a temporary dataset. Both read `app.files`. The main window owns the
native files provider and drains the mod's outgoing request on its next poll.
Rune uses the Luau sender and dispatch sequence here. It supplies no numeric
origin window to the provider.

Hold the main click's published mailbox notification intact across
`Providers::restart("files")`. Let the replacement start, click the mod
button, and wait for the replacement result to paint before forwarding
the held notification. The driver routes only `Newest` events to isolate
publication work from provider status changes.

| Input | Worker | Request / generation | Result |
| --- | --- | --- | --- |
| Main click | Original | 2 / 2 | Rejected on late drain |
| Mod click | Replacement | 2 / 2 | Both traced views read it |

Both startups had the same counters and no dispatch. The enqueue records
tie each click to a different sender and dispatch. The stale trace at drain
matches the original worker and first dispatch. The winning view inputs
match the replacement worker and second dispatch. Dropping the old worker
cancels its revision, which the mailbox checks on drain. The identities
let us verify which result lost.

Both windows committed on the winning publication. Main kept its two-X
closed label. The mod kept four Xs until its own frame, then drew the
eight-X filename. The late drain requested no frame work in either poll
and added zero Luau evaluations. Both scenes and traced inputs stayed put.

## Paint boundary

Each 1× scene has one text run. On the first mod commit with the winner,
the element named the file and all eight nontransparent CPU glyph centers
lay inside the viewport and their paint clips. Only four fit inside the
animating label rectangle. All eight fit by step 11 and motion ended at
step 31 in this run, counting the commit as step one. The test checks all
eight throughout motion and their final bounds, leaving animation duration
free to change. These are headless steps at a synthetic 1/60 second.
No OS wake, platform submission or physical presentation was measured.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 timeout 265 cargo test --locked \
  -p moonframe-rune --lib -- tests::window_restart --nocapture
```
