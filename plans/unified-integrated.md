# Inspect one conversation while replying to another

17 December 2026, local changes beyond 3315d225. Both renderers run
[one Luau app](../examples/live-studio/README.md). The [picker](unified-pick.md)
returns a public layout identity to its owner. The [review](unified-review.md)
has its own short-lived authority. No selection report, draft, click
payload or permission to write comes back from the layout pick.

```mermaid
sequenceDiagram
    participant R as Reader
    participant H as Host
    participant S as Studio
    participant P as Staged project
    R->>R: Open Map legend and type
    S->>H: inspect-layout
    H-->>S: Friday release, validated against current draw
    S->>S: Why is 09:35 hidden at 239 pt?
    S->>P: Preview stacking below 240 pt
    P-->>S: Inert sample and review ticket
    S->>S: Reject and request a fresh preview
    S->>P: Approve a shared component change
    P-->>R: Reload with times under subjects
    R->>R: Keep typing in Map legend
    S->>P: Review and approve undo
    P-->>R: Original source, newer draft
```

## What ran

- [GPUI](../crates/moonframe/src/studio_window.rs#L358) used pointer and
  keyboard events in a 1280 × 840 headless window. It cancelled the first
  pick, then inspected another subject. The checked proposal showed the
  time below that subject. Clicking the inert sample left its ticket
  unchanged. Reject preserved source bytes. The test observed two real
  watcher reloads, checked visible list labels, typed another character
  after approval and proved byte-for-byte restoration with the newer
  draft intact. See the [log](../scripts/explorer/raw/unified-integrated/gpui.log),
  [proposal](../scripts/explorer/figures/unified-integrated/preview.png) and
  [undo](../scripts/explorer/figures/unified-integrated/restored.png).
- [Rune](unified-native.md) captured eleven scripted milestones plus an
  ordinary click control on each build. All twelve corresponding images
  matched. The final prefix runs the whole workflow in one process.
- The [GPUI frames](../scripts/explorer/raw/unified-integrated/frames.csv)
  include the pilot and two final runs. Five of seven PNGs matched
  across all three. Apply and undo differed only in the right scrollbar
  strip. ImageMagick found differences bounded by 6 × 305 at (1270,354)
  and 6 × 268 at (1270,391). The first 1270 columns of every corresponding
  capture matched as 8-bit RGBA. The archive retains all variants.
- The [Explorer regression](../scripts/explorer/raw/unified-integrated/files-final.log)
  changed a file row, expanded a folder and kept a later selection after undo.

These are scripted decisions with sample messages, an explicit width,
a local rule-based assistant and disposable project files. Neither host
demonstrated human comprehension, OS focus restoration or arbitrary
editing of a production app. An inspected identity cannot authorize an
edit. The review applies to the shared row component, not just one item.

## Cost of leaving the picker available

Apple M4 Max, macOS 27.0.1. The [driver](../scripts/explorer/unified/measure.py)
loads two [frozen Luau trees](../scripts/explorer/raw/unified-integrated/inputs.json.gz)
on the same GPUI debug executable per run. Each of eight blocks starts
both versions in alternating order. Per launch, four warm-ups precede 24
timed opens alternating between the two threads. The timer spans pointer
motion, down, up, event processing and a forced draw. State checks follow
the timer. The GPUI clock advances virtually. No presentation is measured.

| Run | Previous median / p95 µs | New median / p95 µs | Median paired Δ µs |
| --- | ---: | ---: | ---: |
| [Pilot](../scripts/explorer/raw/unified-integrated/clicks-pilot.csv) | 6058.5 / 6945 | 5725.5 / 7004 | +26.5 |
| [Concurrent lint](../scripts/explorer/raw/unified-integrated/clicks-lint.csv) | 5617.5 / 6365 | 5950 / 6660 | +248.5 |
| [Final](../scripts/explorer/raw/unified-integrated/clicks.csv) | 5267 / 6113 | 5135.5 / 5777 | −195.5 |
| [Repeat](../scripts/explorer/raw/unified-integrated/clicks-repeat.csv) | 5162 / 5797 | 5196.5 / 5583 | +61.25 |

Each arm pools 192 clicks. Each paired delta subtracts the two launch
medians within a block before taking the median across blocks. The pilot
predates consolidation of GPUI command routing. Lint overlapped the
second batch. The final two batches ran after lint and disagree on
direction. There is no consistent speedup. These numbers do not isolate
the cost of adding the Rust command to an older host.

![All 32 pairs](../scripts/explorer/figures/unified.svg)

## Reproduce

Use the example instructions above for interactive use. To run the GPUI
check on a Mac with a Metal device, start in the checkout root.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
export MOONFRAME_STUDIO_SHOTS="$(mktemp -d)"
cargo test --locked -p moonframe --no-default-features \
  --features markdown,alacritty,docs,messaging,studio,capture \
  --lib -- studio_window::inspect_inbox_without_opening --ignored --nocapture --test-threads=1
```

Use the executable in Cargo's Running line as the first argument to
`python3 -B scripts/explorer/unified/measure.py BINARY NEW.csv`. The offline
[GPUI verifier](../scripts/explorer/unified/replay.py) checks stored events,
image hashes and the recorded region comparisons. The
[Rune verifier](../scripts/explorer/unified-native/replay.py) checks the saved
text and image evidence. Neither reruns the native app during archive replay.
