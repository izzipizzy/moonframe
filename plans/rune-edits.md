# Editing a running Rune inbox

15 December 2026. The initial Rune window kept search focused and
`thread/34` selected through a private preview, apply and undo. The
[headless test](../crates/moonframe-rune/src/tests/inbox/window_agent.rs)
uses the same scrolled inbox and Inspect Element pick as the
[file reload test](window-rune.md).

## What changed

The host passes the loaded `left` module's exact source, an approved
replacement and `EditPermission::ApplyAndUndo` to `WindowAgent::with_edit`.
The replacement clones the feed and the selected record in the view,
then changes that copy's preview. An inline expression keeps UI calls
on their original source lines. The client sends only methods and
revision tokens. The test checks the original module file after each
step. It sends no input or reload between pick and undo.

Rune posts the request to the initial window's `update_if` queue.
[The callback](../crates/moonframe-rune/src/windows.rs) borrows the
shared workspace directly. The usual UI accessor would mark even a
read as a change. A true result from `drain_live` requests a frame and
informs the other windows. The preview left the workspace view count,
Rune commit count, wake deadline and shared change counter untouched.
Retrying the preview after undo returned `stale` without a redraw.

## Observations

The runtime measured 400 × 600 points at scale 1. Each verification
used the original capture token. The preview label started at (52, 180)
and stayed 23 points high. Only its width transitioned.

| Request | Text on first frame | First width | Settled width | matches | current |
| --- | --- | ---: | ---: | --- | --- |
| Preview | Draft: sample 34 | 110 | 110 | true | true |
| Apply | Draft: edited | 108.64 | 82 | false | false |
| Undo | Draft: sample 34 | 83.36 | 110 | true | false |

Search retained `a` in both the native field and Luau state. The selected
row stayed at (0, 147) with size 400 × 64, and the 384-point viewport
kept its 2,059-point offset. All visible conversation names kept their
bounds on the first frame and after settling.

A second test had two Rune windows showing `Draft: edited`. Closing the
initial window restored the original draw and disconnected the client.
The surviving window displayed `Draft: sample 34` again without further
input. A newer owner draw invalidates undo, including cleanup on close.

## Reproduce

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked -p moonframe-rune --lib -- tests::inbox::window_agent --nocapture --test-threads=1
```

The driver delivers each posted callback to Rune by hand and inspects
visible layout elements. These measurements exclude OS event delivery,
GPU presentation and physical display timing.
