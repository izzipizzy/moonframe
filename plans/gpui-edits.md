# Live inbox edits in GPUI

The [initial window](../crates/moonframe/src/app/main_window.rs) holds the
agent and its wake task. Each request runs on that window's GPUI executor.
Only a successful swap calls `cx.notify()` on the app entity. The main
window's release hook closes the session and attempts to restore any
still-current edit because a pop-out can retain the same workspace.

## Native observations

The [headless test](../crates/moonframe/src/e2e/window_agent.rs) selects
`thread-74` in a 128-row inbox and picks its avatar. The host supplies the
exact original module and a version that clones the feed and selected
record, changing only its preview text. The client submits a method and a
revision. Each operation uses the preceding reply's revision. Verification
always uses the original capture.

| Operation | Visible text | GPUI redraw | Matches capture | Capture current |
| --- | --- | --- | --- | --- |
| Preview | Draft: Sample | No | Yes | Yes |
| Apply | Draft: Edited | Yes | No | No |
| Undo | Draft: Sample | Yes | Yes | No |

The same GPUI focus handle stayed focused. The selected row stayed at
(0, 117.5, 360, 63) and the red avatar's painted quad at (10, 133, 32, 32).
The row center relative to the pane and its 64-point stride give a scroll
offset of 4,619 points. The inspector recorded the whole draft text at
(52, 150, 110, 22.5) in each frame. These are logical points in a headless
window. Text comes from the visible prepaint record, without pixel OCR.

No keystrokes, explicit refreshes, reloads or file writes occur between
pick and undo. The fixture checks the original module bytes afterwards.
Repeating preview fails as stale without drawing. A later workspace draw
can also invalidate undo, even if it looks identical.

## Closing the main window

When the same inbox was open in a pop-out at the first row, the two
windows requested different ranges of the same list. Preview returned
`stale`. Scrolling both windows to the same range kept the revision
current. The close test confirmed the edited draft before closing the
main window, then found the original text in the shared workspace with
the pop-out still open and the client disconnected. It checks workspace
state after close, without measuring the pop-out's pixels.

## Reproduce

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked -p moonframe \
  --lib --no-default-features --features markdown,alacritty,docs,messaging,studio \
  -- e2e::window_agent --nocapture
```
