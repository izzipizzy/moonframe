# Rune watched both reviewed palette edits

Both [independent submissions](seven-7.md#independent-submissions) passed the
[Rune tests](../crates/moonframe-rune/src/tests/command_palette/review.rs#L273).
Each used one headless 800 × 600 window at 1×, dark Spotlight, with
the [shared review driver](../crates/moonframe/src/e2e/palette_review.rs)
and a disposable project. Apply and fresh undo each needed a successful
worker receipt, a real watcher wake, a pending full reload and a new
action revision on the next frame. The driver waited up to five seconds
for each receipt and wake. No reload was injected.

Rune typed `run` one key at a time. Down moved from A to disabled B.
Return sent nothing before apply, after apply and after undo. The query
field kept focus through both writes. On reorder the stored index stayed
at 2, but the cursor id and the field's Return binding still pointed to B,
now first. Backspace produced `ru` and chose the first match again, B at
index 1. B stayed unselected and the operating API rejected it as disabled.
Only A and B appeared in the child's catalog. The shell's catalog stayed
empty. After undo, Down selected A. The parent count was zero with Return
queued, one for A after the next frame and still one after settling.

## What Rune composed

[Both traces](../scripts/explorer/raw/live/pick-6-rune.csv) agreed. First
means one frame after the watcher wake. Settled samples follow 30 more
simulated 60 Hz frames. The commit counter tracks rebuilds and can stay
constant while geometry animates.

| Change | Detail beside Run B | First width → settled (pt) | Glyph centers inside box / on line, first → settled |
| --- | --- | ---: | ---: |
| Apply | Local · Unavailable: Save first | 58.47 → 165.97 | 8/27 → 27/27 |
| Fresh undo | Needs sync | 174.53 → 67.03 | 9/9 → 9/9 |

Between writes the parent changed the detail to “Local · Unavailable: Needs sync”.
Undo retained the new reason. On apply, 19 glyph centers lay beyond the
animated text box even though their own clips included them. A bounds
check alone would undercount the first frame. The test counts CPU glyph
instances with positive alpha on the detail line, which has no trailing
content. It checks the same line count on both frames and that all centers
fit once settled. This does not establish hit testing, GPU presentation,
screen reader output or physical input latency. The fixture starts from
a known owner and command.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo test --locked -p moonframe-rune --lib command_palette::review:: -- --nocapture --test-threads=1
```
