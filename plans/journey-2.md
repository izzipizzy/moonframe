# GPUI from a picked reason to fresh undo

The [single journey](../crates/moonframe/src/e2e/command_palette/journey.rs#L188)
passed in one headless 900 × 700 GPUI window. The test operator clicked
“Save first”, then “Unavailable: Needs sync” after reorder and Backspace.
Each click selected the exact text in the inspector. A fresh client learned
the target through the installed window agent each time. Both proposals
left the inspector frame counter and action revision unchanged. The
[host](../crates/moonframe/src/e2e/palette_review.rs) separately previewed,
approved and published each change in a disposable project.

| Full watcher reload | First frame | Settled frame | B detail on both | Unclipped width | Query |
| --- | ---: | ---: | --- | ---: | --- |
| Apply | 23 | 27 | Unavailable: Save first | 165 pt | run |
| Undo | 55 | 59 | Needs sync | 72 pt | ru |

Both first frames immediately followed the pre-reload frame. The
[raw GPUI records](../scripts/explorer/raw/live/journey-2-gpui-final.txt) give
microseconds from entering host publication through the worker receipt,
file event, reload start and end, canvas paint callback and settled checks.
The first paint callbacks were at 246.116 and 444.711 ms respectively.
Undo’s file event arrived at 220.986 ms. These are individual samples
including watcher debounce and test scheduling. Settling forces four frame
cycles. No physical presentation or glyph coverage was measured.

The same native field retained focus. B’s ID and submit binding survived
reorder while the stored index stayed 2. Backspace selected the first
match, still B, at index 1. With picking off, Return on B before apply,
after apply and after undo each produced one palette update and zero parent
updates. Down then Return delivered A exactly once and cleared the query.
The [key driver](../crates/moonframe/src/e2e/command_palette/review.rs#L331)
uses GPUI key events without simulated IME insertion.

## Accessibility

The [pilot](../scripts/explorer/raw/live/journey-2-gpui.txt) had no Run B
button or reason in GPUI’s activated test tree. The [row renderer](../crates/moonframe/src/render/named.rs#L20)
now gives a declared row its usual accessible name even when it has no
click listener. The [test](../crates/moonframe/src/e2e/command_palette/journey.rs#L46)
checks the exact name “Run B” plus the current displayed reason initially,
after apply, after the new input and after undo. B never advertised Click.
Run A retained Click throughout. The test tree does not report an explicit
disabled flag. No OS accessibility client or physical keyboard was used.

The renderer uses the existing stack name rules. It reads no private action
payload. The naming helper has no window activation flag, so disabled
declared rows also build their names on draws with accessibility inactive.
Ordinary noninteractive rows still skip naming. The paired traces include
watcher delays and cannot isolate the cost of naming.

## Reproduce

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo test --locked -p moonframe --lib --no-default-features \
  --features markdown,alacritty,docs,messaging,studio -- \
  e2e::command_palette::journey::pick_to_undo --nocapture --test-threads=1
```
