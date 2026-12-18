# GPUI reviewed palette edits

Both [archived submissions](seven-7.md#independent-submissions) passed the
[GPUI watcher tests](../crates/moonframe/src/e2e/command_palette/review.rs#L366)
using the [shared review and commit path](../crates/moonframe/src/e2e/palette_review.rs).
Each run kept one 900 × 700 headless window and the original field focus
handle. The first inspector frame after each full reload was the frame
immediately following the watcher’s recorded frame. It agreed with the
settled draw on B’s text, unclipped detail bounds width, query and cursor.

* Apply showed “Local · Unavailable: Save first” at 222 points with query
  “run”. Both the cursor ID and native Return binding still targeted B.
* Reorder put B first and changed the reason to “Needs sync”. The stored
  index stayed at 2 until Backspace changed “run” to “ru” and selected
  the first match, B at 1. Undo kept that input and showed “Needs sync”
  at 72 points. Both writes invalidated the previous action revision.
* Return on B before apply, after apply and after undo each ran one child
  update and zero parent updates. Down then Return on A ran one child
  and one parent update for Return. The parent counted one receipt for A.
  The query cleared and focus stayed in the same field. Only A and B
  appeared in the child catalog. The shell exposed no actions.

[Raw observations](../scripts/explorer/raw/live/pick-2-gpui.txt) use
microseconds from entering the review helper. Each row below is a single
sample in milliseconds, including test scheduling and watcher debounce.
The first paint timestamp comes from the test canvas callback. Settled
includes four forced frame cycles and validation.

| Submission | Edit | Publish returned | File event | Reload began | Reload ended | First paint | Settled |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Ordinary | Apply | 5.625 | 16.743 | 220.110 | 226.005 | 227.131 | 231.231 |
| Ordinary | Undo | 5.258 | 15.876 | 216.668 | 222.749 | 223.911 | 228.147 |
| Declarative | Apply | 6.912 | 17.531 | 224.556 | 230.472 | 231.565 | 235.446 |
| Declarative | Undo | 5.059 | 15.352 | 221.288 | 226.938 | 228.070 | 231.980 |

Two harness issues mattered. Picking consumes Down and Return, so the test
turns picking off during key delivery. GPUI’s simulate_keystrokes adds a
synthetic newline if Return propagates. That path reset the cursor to A
with unchanged query text. The [key driver](../crates/moonframe/src/e2e/command_palette/review.rs#L329)
sends a KeyDownEvent through the focused editor and counts successful
updates separately in both owners. This leaves physical keyboard and IME
behavior, glyph rendering, display presentation and exact message arrival
times unmeasured. This test starts from a known fixture and target.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo test --locked -p moonframe --lib --no-default-features \
  --features markdown,alacritty,docs,messaging,studio -- \
  e2e::command_palette::review:: --nocapture --test-threads=1
```
