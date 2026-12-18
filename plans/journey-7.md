# Typing with the palette inspector armed

The [GPUI](../crates/moonframe/src/e2e/command_palette/cost.rs#L67) and
[Rune](../crates/moonframe-rune/src/tests/command_palette/cost.rs#L32)
ignored tests use the [same disposable project](../crates/moonframe/src/e2e/palette_fixture.rs)
with the production Luau palette, the six-command parent, default empty
reason prefix, real stylesheet and an 800 × 600 headless window. Off starts
without a session or picker. Armed installs the [journey agent](../crates/moonframe/src/e2e/palette_review.rs)
with read access, inspection and a host proposal queue, then starts picking
before timed input. The picker stays active. No pointer movement, client
requests, actual pick, approval or reload happens during this measurement.

## Measurements

**Arming inspection increased typical input time on both hosts. The idle
counters were identical with inspection off and on.** These were sequential
unoptimized test runs on one shared macOS 27.0.1 arm64 machine. Both test
executables contained the same 19,360-byte palette, SHA-256
`87b428cd97f88fd992208ac40acddf092bc58c2b03fd99d5f65dc61c4d1be1ab`.

| Input to observed draw, ms | Median | p95 | p99 | Max |
| --- | ---: | ---: | ---: | ---: |
| [GPUI](../scripts/explorer/raw/live/journey-7-gpui.csv) off | 1.633 | 5.301 | 6.289 | 7.098 |
| GPUI armed | 1.860 | 5.335 | 6.834 | 8.552 |
| [Rune](../scripts/explorer/raw/live/journey-7-rune.csv) off | 1.752 | 2.300 | 2.546 | 2.551 |
| Rune armed | 1.895 | 2.317 | 2.484 | 2.769 |

Matching each key by pair, cycle and direction gives a median armed minus
off difference of **+0.180 ms on GPUI and +0.108 ms on Rune**. The armed
window had a higher median in 9 of 12 GPUI pairs and 11 of 12 Rune pairs.
One GPUI armed sample crossed 8.33 ms. The timing omits display scheduling
and presentation, so it cannot establish a 120 Hz frame rate. Each edit
ran one Luau view and reached the expected focused field and query.
GPUI painted once per edit. Rune committed once on the first edit of
each window and twice on subsequent edits in both modes.

Every no-input interval had zero Luau view runs. During the first simulated
second GPUI processed 20 callbacks and painted twice. It painted twice
again with zero callbacks in the next second. The field retained focus
during typing. The probe cannot assign the paints to a specific cause.
Rune committed once in the first second and zero times in the next.
No Rune tick reported ongoing animation or a pending wake deadline.
These counts held in both modes in every measured window.

## What the clocks count

Each arm gets a fresh window per pair. After entering “run” and letting opening
animations settle, each repeats Backspace → “ru” and n → “run” ten times.
Both queries keep the same five matching commands. This exercises the
focused editor, filtering and redraw with a stable row set. Neither key is
reserved by the picker. Alternating which arm went first balances order.
Pairs 0 and 1 warmed up each host. Pairs 2 through 13 give 240 timed edits
per mode per host. Repeated edits in one window are correlated. The
percentiles use nearest rank, with the ordinary median for p50.

* GPUI starts before `simulate_keystrokes` and timestamps a canvas callback
  after the main view paints. The first callback with matching focused input
  and Luau query wins. Draws include all canvas paints through executor drain.
* Rune starts before dispatching a constructed key event and ends on return
  from one 1/60 s simulated frame. It checks focused input and component
  query immediately afterward. Draws count runtime commits. A commit can
  be followed by more animation without another commit.
* We record [the first second after typing](../scripts/explorer/raw/live/journey-7-tail.csv)
  separately. Idle rows in the main CSVs cover the next second. GPUI
  advances its test clock
  by 60 ticks at 60 Hz, runs pending frame callbacks without forcing a
  refresh, then drains the executor at each tick. Rune drives 60 frame calls
  at the same simulated interval. This probes pending work in each harness.
  It does not measure a sleeping OS process, CPU utilization or display
  refreshes. In both CSVs `views` counts workspace view runs. On idle rows
  `requests` counts GPUI callbacks or Rune frames returning animation active.
  `deadlines` counts Rune ticks with a pending wake, potentially the same
  deadline many times. Unprobed fields are zero fill, including idle `ns`.

Compare modes within each host. Input injection, clock behavior and draw
boundaries differ. Neither endpoint verifies glyphs reaching a display.
The comparison combines picker and session costs. It cannot isolate either
one or predict performance under inspection traffic, IME input, a stalled
producer or GPU work. These are scripted controls.
[Previous authors](pick-7.md) worked on prepared sources. No independent
author, intervention count or correction time is measured here.

## Earlier runs

Keep the [GPUI pilot](../scripts/explorer/raw/live/journey-7-gpui-pilot.csv)
and [Rune pilot](../scripts/explorer/raw/live/journey-7-rune-pilot.csv)
separate. Only their first no-input second was sampled. The GPUI binary
embedded the earlier version sharing one text call between detail and reason
(SHA-256 `ae062df970348a5ecc7f411c0a7ac25a378a65108a1a1fb8e9c130c3fc6fe623`).
The Rune pilot already had the dedicated reason call. Both pilot tests
passed. We repeated both after that edit to compare identical Luau.

## Reproduce

Run serially from the repository root. Capture both output streams. Keep
the suffix after `palette_cost,` for each host and `palette_tail,` for the
combined post-input file on each matching line, including the first
line where the test runner may prefix the test name. The raw CSVs retain
warmups and idle rows. For input latency, select pair ≥ 2 and event other
than idle, grouped by host and armed.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging,studio -- command_palette::cost::paired_input --ignored --nocapture --test-threads=1
cargo test --locked -p moonframe-rune --lib -- command_palette::cost::paired_input --ignored --nocapture --test-threads=1
```
