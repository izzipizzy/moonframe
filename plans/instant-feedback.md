# Immediate feedback on a Luau state change

16 December 2026 · [Regression](../crates/moonframe-rune/src/tests/motion.rs) ·
[All row fills](../scripts/explorer/raw/live/rune-row-fills.json)

A click can reach Luau immediately while feedback takes many frames to
reach its intended color. Authors can already specify the following rule.

```luau
styles = {
    [".signal"] = { background = "#ff00ff", transition = "none" },
    [".signal:on"] = { background = "#00ff00" },
}
```

Set the row's `class` to `"signal"` and change its `state` from `"off"`
to `"on"`. Rune used to apply the same color spring whatever the rule.
[The style adapter](../crates/moonframe-rune/src/style.rs#L178) now uses
Rune's instant spring for an explicit `none` or a duration of zero. A child
with its own nonzero transition restores Rune's default spring. Siblings
keep their own motion. The setting follows Rune's inherited layout and
color spring. Other properties, including text color and entrance and
exit effects, can have their own animation. Positive durations, delays and
easing curves still lack exact translation to Rune.

## What changed in the first frame

On macOS arm64 with the pinned Rune runtime, one pointer press and
release updates four keyed rows in one window. After settling, observe
the displayed fill in `Runtime::elements` at step zero, then advance 120
times in fixed 1/120 second steps. Colors below use rounded 8-bit sRGB.
The threshold is the first sample with green ≥ 200 and red and blue ≤ 90.

| Row | First changed step | Threshold before → after | Exact green before → after |
| --- | ---: | ---: | ---: |
| Class with `none` | 1 | 24 → 1 | 53 → 1 |
| Inline `fade 0ms` | 1 | 24 → 1 | 53 → 1 |
| Ordinary sibling | 1 | 24 → 24 | 53 → 53 |
| Child with `fade 300ms` | 1 | 24 → 24 | 53 → 53 |

Both opt-outs went from (254, 27, 253) to (0, 255, 0) at step one.
All 121 samples matched across builds for the sibling and child.
These are deterministic headless animation steps. They measure neither
CPU time nor display latency. The [guest experiment](first-click.md)
uses a separate transaction-wide switch to isolate color motion.

## Reproduce

Run the same test on the local baseline derived from `3315d225` with the
deferred Rune gallery, first without and then with the spring selection
in `looked`. Use the same checkout of the app components in both builds.
The first run fails its immediate-fill assertion after emitting the trace.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked --offline \
  -p moonframe-rune --lib tests::motion:: -- --nocapture
```

The JSON after `ROW_FILLS` is a frame-major array with one RGBA tuple
per row, in the order above. The archive test compares every control
sample and recomputes both cutoffs from the two recordings.
