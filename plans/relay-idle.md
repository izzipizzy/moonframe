# Relay search idle on GPUI

17 December 2026. The two post-blur paints per virtual second in the
[earlier run](relay-native.md) came from the test driving an inactive
GPUI window. Activating the simulated window before input fixed all six
cases. No platform, application or cursor policy change was required.

## Controlled run

One debug test binary ran the original Relay review and undo journey
twice. A temporary switch controlled only the call to
`win.activate_window()` on GPUI's TestWindow. Both runs used the default
blinking cursor. Each result below held at 260, 280 and 320 pt with
sidebar tracing off and on. Each interval is eight 125 ms executor
advances with no forced refresh. The counter increments during canvas
paint. Settling after the click and blur precedes the idle intervals.

| Test window | Search focus-out events | Before input | Focused | First second after blur | Second second |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Inactive](../scripts/explorer/raw/relay-idle/inactive.log) | 0 | 0 | 2 | 2 | 2 |
| [Active](../scripts/explorer/raw/relay-idle/active.log) | 1 | 0 | 2 | 0 | 0 |
| [Final regression](../scripts/explorer/raw/relay-idle/regression.log) | 1 | 0 | 2 | 0 | 0 |

The search handle lost focus in both experimental arms. Only the
active window delivered the event. The inactive run reproduced the
problem without changing the cursor policy at any point.

## Why

* GPUI Kit at `8ee238f`, `crates/base/src/input/base/state.rs` lines
  2973 and 1858, focuses the input and starts the blink timer directly
  on a press. The timer can run even when the window is inactive.
  The cursor visibility check at line 4571 independently requires an
  active window.
* GPUI 0.3.0, `src/window.rs` lines 4322–4332, substitutes an empty
  focus path for each inactive frame when notifying listeners.
  `src/app/context.rs` line 568 requires the old path to end at the
  input for its blur callback to run. A changed handle alone is
  insufficient.
* GPUI Kit stops blinking in the input blur handler at line 4602.
  Missing that callback left the timer notifying the input at the
  default 500 ms interval. GPUI's test platform simulates activation
  on its foreground executor without touching the desktop.

The [test](../crates/moonframe/src/e2e/relay.rs) now activates the
headless window, counts actual focus-out events and requires two
focused paints followed by zero paints and zero Luau view runs over
both idle seconds. It no longer switches to a steady cursor.
The paired logs retain the motion lines and test outcomes from the
local review flow before the agent adapter change.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked --offline -j2 -p moonframe --no-default-features --features markdown,alacritty,docs,messaging,studio --lib -- e2e::relay:: --nocapture --test-threads=1
```

These are headless paint counts. Native activation, compositor
presentation and physical latency remain unmeasured.
