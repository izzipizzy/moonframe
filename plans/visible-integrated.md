# Does pointing change the result?

![The point within each measured name box](../scripts/explorer/figures/hit.png)

Both [headless hosts](visible-pick.md) used a visible point to start the
[Relay edit](relay-integrated.md), then picked again after the view changed.
Two complete runs covered 260, 280 and 320 pt, each with sidebar tracing
off and on. Each run had 24 successful point lookups and 12 blocked status
writers. Only the four narrow cases allowed the client to request a change.
All cases exercised local review and undo. Search and selection survived.
No client had permission to open a conversation.

## One unexpected paint change

At 280 pt we expected zero changed list pixels. Rune reported
[76](../scripts/explorer/raw/visible-integrated/extra-pixels.log).
The [three-image probe](../scripts/explorer/raw/visible-integrated/opacity.log)
took a frame before picking, another after picking and a third after reload.
The first and third matched in the list. The middle one differed in 81
color channels. Glyph opacity was 0.9996751 instead of 1.0. The inspector
had given unkeyed text temporary keys, restarting its entrance animation.

The [Rune renderer](../crates/moonframe-rune/src/render.rs) now keeps
the original keys for host tracking. A passive text child drawn directly
by a stack gets a private trace marker. Its [parent check](../crates/moonframe-rune/src/inspect.rs)
still tests the child's clip, point and visibility. Unrecognized unkeyed
children, a different owner and independent controls stop the walk.
The new assertion compares list pixels before and after every pick.
All 12 Rune pairs per run had zero changes there. We kept exact pixel
comparisons. There is no color tolerance.

| Changed pixels at 260 pt | Apply | Undo |
| --- | ---: | ---: |
| GPUI whole image replay | 35,180 | 26,394 |
| Rune live list region | 9,259 | 6,912 |

At 280 and 320 pt, both counts were zero on both hosts. These pairs match
the [earlier runs](../scripts/explorer/relay/rows.csv). The regions and
raster scales differ. Use the numbers as within-host regression checks.
The named boxes come from an independent observation before arming the
picker. The replay checks that a later recording supplied the hit.
It does not claim that those observations were made on the same frame.

## Focus and idle

One [GPUI pilot](../scripts/explorer/raw/visible-integrated/extra-draw.log)
painted three times during one focused second with tracing at 280 pt.
The cause remains open. We retained the two-paint assertion, recorded
16 virtual 125 ms ticks and required a second full second at the same
500 ms cadence. Both integrated runs gave two paints in each second
and zero for the two seconds after blur. Rune had no commits, Luau
views or pending deadline during settled idle. The debug search timers
include driver settling and cannot measure time to screen.

The [macOS guest](visible-native.md) independently exercised native
selection, keyboard input and marked text. Do not conflate that AXPress,
which opened a synthetic conversation, with the host-only layout pick
which dispatched nothing. [Studio](visible-studio.md) exercises the
reviewer's surface separately. A single human journey joining these
three results is still open.

## Reproduce

Run the [GPU commands](relay-native.md#reproduce) twice. Save the lines
starting with relay, visible or test result, removing the test runner
prefix from the first record. The [recordings](../scripts/explorer/raw/visible-integrated)
retain both runs, the early failures and diagnostics. From the extracted
archive or checkout run the following.

```sh
python3 -B scripts/explorer/relay/test_visible.py
python3 -B scripts/explorer/visible-native/replay.py
python3 -B scripts/explorer/figures/hit.py > /tmp/relay-hit.svg
```
