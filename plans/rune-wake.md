# When does Rune drain a provider wake?

The [previous VM run](window-attribution.md) left 13.5925 ms between
publication and acceptance at the median. In all eight traced Rune
openings the [log](../scripts/explorer/raw/windows/rune.log) shows one
main draw with the tree still closed between enqueue and publication.
For the six warm openings, acceptance followed that draw by 15.291 to
25.685 ms (median 20.3415 ms). Publication to acceptance ranged from
2.218 to 17.121 ms. The earlier log has no poll timestamps.

## Where the time can go

The [Rune adapter](../crates/moonframe-rune/src/lib.rs) sends an event
and calls the waker on the publishing thread. In Rune at
`a8ca769b` the desktop waker posts `WakeEvent::App`
(`crates/rune/src/window.rs`). For a visible, uncovered window,
`window/lifecycle.rs` requests redraw. On macOS the draw can return
while waiting for a display opportunity (`window/draw.rs` and
`platform/display_link.rs`). The ordinary wake path also acquires a
drawable before advancing the frame. Rune calls the app poll during
frame processing (`runtime/frame.rs`).

That leaves room for the prior frame, event delivery, pacing and drawable
acquisition before poll entry. After entry, Moonframe checks pending
reloads, other UI work and menus, then collects pending events before
taking each mailbox. No extra timer or retry separates a successful send
from the wake call. The old timings are consistent with pacing, but do
not identify an avoidable delay. No scheduling change here.

## Reading a live trace

Enable `RUST_LOG=moonframe::interaction=trace`. All three new events
carry `renderer="rune"` and wall-clock Unix microseconds in `at_us`.

| Stage | Boundary |
| --- | --- |
| `published` | Existing worker revision, before mailbox insertion |
| `wake_request` | Successful Newest send, just before calling the waker, with `provider` |
| `poll_entry` | Start of any main-window poll, including unrelated work |
| `mailbox_drain` | Just before taking Newest, with `provider` |
| `accepted` | Existing revision check succeeded, before workspace application |

For an isolated delivery, match worker, dispatch, request and generation
on the two revision records. Find the same provider's drain immediately
before acceptance and the last main poll preceding that drain. A poll can
already be running when the worker sends. The receiver can even drain
before the wake trace. Flag overlaps and ambiguous joins. A poll entry
does not identify which OS event ran it.

One queued notification can cover multiple publications. A replacement
inherits the pending wake and a cancelled revision may drain as `stale`.
Unversioned mailboxes have no revision marks. Do not assign the wake
to each revision or infer a missing wake from a replacement. Logging
itself costs time, and wall-clock adjustments can invalidate intervals.

## Headless check

The [test](../crates/moonframe-rune/src/tests/wake.rs) waits for two
separate publications by a real Latest worker before driving Rune's
frame. The first requests one wake. The second replaces it in the
mailbox. One main poll drains and accepts request 2, which the Luau view
shows. An idle poll returns false, adds no view evaluations and leaves
no wake deadline. The waker signals a channel in this test. It exercises
the production send and poll without measuring the OS event loop or
display. Tracing adds no forced frames, timers or payload inspection.
With tracing disabled there is no provider-name copy or timestamp read.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 timeout 265 cargo test --locked \
  -p moonframe-rune --lib tests::wake
```
