# Inspecting a running Rune inbox

15 December 2026. The same private capture detected a change in the draft
preview and matched the original draw again after undo. Search kept the
keyboard throughout. The selected conversation stayed 117 points below
the top of the list viewport.

## Window ownership and wakes

The [builder](../crates/moonframe-rune/src/launch.rs) takes one grant.
The last call to `capture_on_pick` or `window_agent` wins. Only the initial
`Ui` receives the agent. Rune mod windows share a workspace, so
[the picker](../crates/moonframe-rune/src/inspect.rs) checks the window
before finishing the workspace grant.

During setup the initial window binds the agent wake to its own
`AppHandle::update_if`. At the pinned Rune revision (`a8ca769`), the
general setup waker requests a frame for a visible window. An update
returning false with no transaction work lets the event loop skip that
frame. The [wake handler](../crates/moonframe-rune/src/windows.rs) drains
against the shared workspace. Reads leave the workspace unchanged and
schedule no timer. Closing the window attempts [guarded undo](rune-edits.md)
and drops the agent. An
already queued wake then has nothing to drain. A second headless window
picked the same owner and left the main session waiting. The main pick
then succeeded. Closing the main window with a worker request queued
disconnected both that reply and subsequent requests while the second
window remained open.

## Reproduction

Run the [headless tests](../crates/moonframe-rune/src/tests/inbox/window_agent.rs)
from the repository root.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked -p moonframe-rune --lib -- tests::inbox::window_agent --nocapture
```

The temporary app copies the real conversation list, avatar, count bubble
and stylesheet. Its sole grant covers owner `left` and input `left`, an
ordinary list of 80 synthetic records. The test scrolls to row 32 plus
11 points, selects `thread/34`, clicks search and types `a`. It starts
Inspect Element with Command-Option-I on macOS and clicks the selected
name through Rune hit testing.

Before the fix, that click produced a ready capture but took keyboard
focus away from search. The [inspection layer](../crates/moonframe-rune/src/render.rs)
now uses Rune's `preserve_focus_on_press(true)`. No refocusing is needed.
The test edits only the temporary Luau draft branch, presses Command-R,
then restores the original bytes and reloads again. It types `b` and
Backspace after each reload, checking both the native field and Luau
state for `ab` and `a`. The client only reads and releases the capture.

## Observations

Rune runtime at 400 × 600 points, scale 1. Rectangles below are
`[x, y, width, height]` in points after settling. Each rectangle equalled
its visible bounds. The list viewport height was 384 points throughout.

| Stage | Search | Selected row | Name | Preview | Scroll offset |
| --- | --- | --- | --- | --- | --- |
| Before pick | [0, 0, 400, 30] | [0, 147, 400, 64] | [52, 155, 66, 23] | [52, 180, 110, 23] | [0, 2059] |
| Pick | [0, 0, 400, 30] | [0, 147, 400, 64] | [52, 155, 66, 23] | [52, 180, 110, 23] | [0, 2059] |
| Edit | [0, 0, 400, 30] | [0, 147, 400, 64] | [52, 155, 66, 23] | [52, 180, 83, 23] | [0, 2059] |
| Undo | [0, 0, 400, 30] | [0, 147, 400, 64] | [52, 155, 66, 23] | [52, 180, 110, 23] | [0, 2059] |

| Original revision checked after | Visible preview | matches | current |
| --- | --- | --- | --- |
| Pick | Draft: sample 34 | true | true |
| Edit | Unsent draft | false | false |
| Undo | Draft: sample 34 | true | false |

Undo recovered the checked tree and read set on a newer revision. The
test checks selection in both owner state and the checked row and compares
all visible conversation name bounds on the first frame of each reload
and again after settling.

The headless driver delivers the posted callback to `Runtime::update_if`
by hand. Each request produced one wake, returned false from that update,
and left the Rune commit count, workspace view count and wake deadline
unchanged. This exercises Rune layout, input, polling and the real
session. It does not measure OS event delivery, GPU presentation or
filesystem watcher timing.
