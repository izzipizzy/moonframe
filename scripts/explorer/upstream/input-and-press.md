# Two renderer decisions after the live review trials

## GPUI 0.3.0 · bind fallback clicks to the requested control

[Current standalone patch](../overlap-press/gpui.patch) ·
[Guest reproduction](../../../plans/overlap-press.md) ·
[Observed callbacks](../figures/overlap.png)

Apply this patch alone. It includes the earlier geometry and listener
changes. The previous fallback let a different control handle a valid
request at a shared coordinate. The new fallback checks the rendered
hitbox and calls the bound handlers directly. Explicit accessibility
handlers retain priority. In the [focus trial](../../../plans/press-focus.md)
the revised fallback kept typing in the draft in four cases where
synthesized mouse events moved it. A handler could still request focus
and real pointer clicks kept their previous behavior. See the
[focus and typing matrix](../figures/focus.png).

Both builds let an explicit AXFocused write target a disabled button.
AXPress on that button left the draft alone. Keep the focus policy
decision separate from the click patch. Review callers that rely on
bubbling, partial occlusion, large trees and VoiceOver navigation.

### Independent GPUI fix for an interrupted press

Use the [corrected patch](../binding-suite/gpui.patch) against clean
GPUI 0.3.0. It also applies with overlap-press in either order.
The [upstream suite](../../../plans/binding-suite.md) requires Space
down followed by Enter up to click. The correction preserves this
contract and passes all 635 active upstream tests in both configurations.
Ten upstream entries remain ignored. No dependency pin changed.

The [46-case matrix](../../../plans/gesture-bindings.md)
checks which callback receives a release. A left mouse down can start
with both a click and a possible drag. Each rendered frame can remove
either permission. An auxiliary click belongs to its own button.
Space and Enter share a keyboard binding within a focus generation. A repeat cannot start a press. Replacing a handler within
an uninterrupted binding calls the current handler. Once a drag has
started, the payload remains the one it started with.

The [callback results](../figures/bindings.png) include all three
builds. The [previous revision](../gesture-bindings/gpui.patch) passed
all 46 headless cases under the earlier expectations. The correction
changes only the mixed-key result in that matrix. The [guest follow-up](../../../plans/binding-window.md)
retained a scratch drag listener on a Luau button. Only the revision
canceled the four stale releases, with [fresh actions intact](../figures/live_bindings.png).
This covers synthetic mouse and keyboard events in the guest.
The [dense list](../../../plans/binding-cost.md) rebuilt 512 controls
per draw. Opposite-order blocks put median changes within 1 µs of zero
for ordinary draws and both held gestures. [Run order](../figures/dense.svg)
changed the direction in two modes. The guest and dense results apply to
the previous revision. The [corrected patch](../../../plans/binding-verified.md)
also passed the live cases, including continuous and interrupted mixed-key
presses. In 24 new dense pairs the direction of the redraw effect varied
with run order. Use the correction for upstream review.

#### Earlier candidate

The [first patch](../focus-policy/gpui.patch) targeted clean
GPUI 0.3.0. The [reproduction](../../../plans/focus-policy.md) also
covers it on top of the bound-handler candidate. A held mouse or Space
press outlives its original action when a drawn frame drops all click
and drag listeners, then another frame restores them before release.
Clear the pending input when those listeners disappear. Keep a live
drag intact. Leave explicit focus to the control. The
[test matrix](../figures/policy.png) separates this headless regression
from the macOS guest observations. Stock GPUI and the bound-handler
candidate both failed the two interrupted button checks. With the fix
both passed, along with ordinary forward and backward navigation.

The [Moonframe reproduction](../../../plans/button-interrupt.md)
holds a real Luau button across a disabled frame. Stock GPUI fired
on release for both mouse and Space in headless and guest windows.
The independent patch canceled those actions. Both fresh presses
still worked, as did release across two enabled redraws. See the
[action counts](../figures/interrupt.png). These guest counts describe
the first patch only.

### Earlier GPUI candidate

[Standalone patch and tests](../custom-press/gpui.patch) ·
[Reproduction](../../../plans/custom-press.md) ·
[Four-way comparison](../figures/controls.png)

An accessibility Click on a clipped element could invoke a hidden listener
or land on an adjacent control through the synthesized mouse events. An
earlier guard also broke callers that read the proposed layout bounds or
supply an accessible child without its own GPUI hitbox.

Apply this patch alone to a clean package. It keeps the layout rectangle
available to both hooks and authorizes Click after they finish. The final
logical center is available for an ordinary element. A synthetic child
with visible bounds can reach an explicit listener only. The change does
not intercept Focus. A stack tracks ancestor state so late changes can
revoke stale descendants without visiting their subtrees again.

In a disposable test runner all 20 cases passed, including all eight
that failed the previous candidate. The full upstream suite, performance
in a large accessibility tree and physical VoiceOver navigation remain
open. Before sending the patch upstream, review the consequences of
suppressing rotated targets and revoking already registered children on
late transform changes. An ancestor that changes every frame may keep a
legitimate control unavailable.

## Rune a8ca769 · handle one press during a restart

[Standalone runtime experiment](../input-drain/rune.patch) ·
[Focused checks](../../../plans/input-drain.md) ·
[Ordering diagram](../figures/drain.png)

The candidate handles a lone primary press on a resting runtime when
the restart would wait. Hot sessions and mixed input keep their usual
ordering. In the [window comparison](../../../plans/drain-window.md)
all six short candidate clicks advanced one press without forcing a
restart failure. With 55 ms holds no press qualified. Across all six
short pairs the median dispatch advanced 20.91 ms, while the median
change in the capture callback was under 1 ms. No preceding commit gap
fell below one nominal guest period. See the [paired chart](../figures/window.png).

The [search follow-up](../../../plans/drain-async.md) uses those same
binaries and a warm provider. The worker published the answer before
admission in all five early deliveries. Across six short pairs median
time to the changed capture fell by 40.39 ms from mouse-up return.
[Long holds](../figures/async.png) did not repeat the effect. The
worker itself also varied.

The [burst test](../../../plans/drain-stream.md) kept 192 actions in
order with no duplicate or missing actions. The candidate handled
19 of 96 clicks early. The [paired medians](../figures/stream.png)
show a 2.59 ms dispatch advance alongside a 9.77 ms delay in ranking
completion. Both arms had sub-period commit gaps during activity
and zero ticks or commits during the measured idle intervals.
Keep this candidate experimental. [Repeated drag input](../../../plans/drag-order.md)
preserved all 48 moves per sequence, including cancellation and
release outside. A pending timer kept the first press on the ordinary
path. The test supplied the restart waits and advanced the clock for
each scheduled wake. The [controlled macOS windows](../../../plans/drain-control.md)
preserved all 384 clicks. Only 12 of 192 candidate clicks took the
early path. Of 42 releases that encountered a stopped wait, 30 had
two pending actions. That trace recorded queue length only.
Moving dispatch earlier by 0.71 ms at the longer service
target coincided with 6.91 ms less queue delay by paired medians.
Arrival jitter and service overshoot can both shift that queue.
Keep the [timings](../figures/service.svg) separate from the drag
ordering result and retain the current frame opportunity check.

The [fixed arrival schedule](../../../plans/drain-arrival.md) delivered
384 of 384 clicks in order. With 65 ms service, the candidate reached
the end of a burst earlier on average. It also sent the first request
earlier in bursts where it never took the early path on that click.
[Replaying the queue](../../../plans/serial-service.md) shows why small
service overruns accumulate. Require a matched control for the first
send and complete release traces before attributing the difference.

### Rune press followed by a later hover

The [typed repeat](../../../plans/drain-identity.md) found 17 cases of
`PressPrimary` followed by `Hover` from a later input and one physical
key event preceding a press. A hover can execute user code. Keep both
actions for the next frame. To reproduce the ordering check, start with
a fresh scratch path and the pinned Rune checkout at `a8ca769`. The
stage script applies the candidate and limits upstream test registration.

```sh
kit=scripts/explorer
python3 -IB "$kit/input-drain/stage.py" "$PIN" "$WORK/code" --candidate
patch -d "$WORK/code" -p1 --fuzz=0 < "$kit/raw/hover-order/regression.patch"
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR="$WORK/target" \
    cargo test --offline --locked --manifest-path "$WORK/code/Cargo.toml" -j2 -p rune --lib --features hot -- runtime::restart_tests:: --nocapture --test-threads=1
```

The [additional test](../raw/hover-order/regression.patch) sends the
movement 1 ms after the release in input time. A restart wait leaves both
queued. The hover handler observes the press's mutation, each handler
sees its original input time, and a single frame commits. [All nine
restart cases passed](../raw/hover-order/test.log.gz). The [initial
compile failure](../raw/hover-order/compile-fail.log.gz) used an unavailable
transaction callback. The final test reads the active input scope from
the ordinary hover callback. The reduced upstream test registration
leaves unused helpers. Neither the candidate nor this test is in the
shipping dependency.

### Earlier Rune diagnostic

[Matched display-link states](../input-restart/matched.csv) ·
[Timing boundaries and caveats](../../../plans/input-restart.md) ·
[All 36 launches](../figures/restart.png)

In the [draw path](https://github.com/anomalyco/rune/blob/a8ca769b944598e179f33cc6843629b90e6ca831/crates/rune/src/window/draw.rs)
a wait from the display link can return before the runtime handles input.
The [pacing logic](https://github.com/anomalyco/rune/blob/a8ca769b944598e179f33cc6843629b90e6ca831/crates/rune/src/platform/display_link.rs)
also has an immediate opportunity if starting the link fails. Forcing this
path advanced a short click, but every qualifying changed commit landed
within one nominal refresh of the previous one. Keep the diagnostic hook
out of the renderer.

Preserve the [runtime frame ordering](https://github.com/anomalyco/rune/blob/a8ca769b944598e179f33cc6843629b90e6ca831/crates/rune/src/runtime/frame.rs).
Input runs with arrival times. Timer actions, pending transactions, hot
handler replacement and motion catch-up make calling a second frame an
unsafe shortcut.

Require one delivery per action and unchanged ordering across drag,
focus, hot reload, composition, key repeats and timer callbacks. Compare
short and long clicks, continuous motion and an idle control. Record
dispatch, consecutive tagged commits and changed captures. Reject a
change that buys earlier dispatch by bypassing the opportunity check,
redrawing a resting window or delivering an action twice.
