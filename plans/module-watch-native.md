# One Files edit through the native watchers

A [reviewed Files edit](files-native-review.md) now reaches the next
headless frame through the [single-mod loader](module-watch-core.md)
in both native test hosts. Normal application launch still uses full
reload for mod files. The test opts in when installing a real watcher
on a disposable app. It keeps the approved source, worker, watcher,
focus and navigation checks from the ordinary submission.

## First frame on the same executable

On 15 December 2026 each host ran four pairs of native macOS debug tests.
Each test applied the same authored edit, changed the keyboard cursor
and scroll position, then reviewed and published the reverse edit.
Values are medians in milliseconds across four observations per cell.
Every column has its own median. Times start just before review and
include the conditional write. The two hosts have different clocks and
schedulers. Compare the two paths within each host.

| Host | Edit | Path | Event to start | Start to first draw | Total to first draw |
| --- | --- | --- | ---: | ---: | ---: |
| GPUI | Apply | Full | 213.263 | 180.561 | 408.890 |
| GPUI | Apply | Mod | 215.997 | 35.361 | 268.137 |
| GPUI | Undo | Full | 218.606 | 173.094 | 401.197 |
| GPUI | Undo | Mod | 215.394 | 32.710 | 262.073 |
| Rune | Apply | Full | 0.014 | 194.398 | 211.491 |
| Rune | Apply | Mod | 0.019 | 11.690 | 28.891 |
| Rune | Undo | Full | 0.014 | 188.163 | 204.911 |
| Rune | Undo | Mod | 0.017 | 11.278 | 28.352 |

- [GPUI](../crates/moonframe/src/app/watch.rs) records the matching
  filesystem event, then the start of reload after burst collection.
  The [test](../crates/moonframe/src/e2e/explorer/review.rs) records
  reload end and the first paint after the preceding inspector frame.
  Event to start includes the configured 120 ms debounce and scheduling.
  The excess over 120 ms needs measurement in a normal window.
- [Rune](../crates/moonframe-rune/src/watch.rs) records the wake after
  preparation on the notify thread. The
  [test](../crates/moonframe-rune/src/tests/explorer/review.rs) begins
  the frame manually after receipt and wake, then records its return.
  The short wake interval follows from that setup. Active text can
  disappear while an exiting label is still fading. The raw observations
  preserve both flags and opacity.

The [shared assertion](../crates/moonframe/src/e2e/files_review.rs)
checks fresh draw revisions for the base mod and its bound Files instance.
The shell revision stays unchanged only on the incremental path. Both
paths retain selection and newer input through undo. The native tests
check subsequent navigation and the earlier focus and scroll invariants.
These observations establish a first frame in the test hosts. Compositor
presentation, physical display latency and release-window performance
remain unmeasured.

## Why the first GPUI trial fell back

The [pilot log](../scripts/explorer/raw/live/module-watch-pilots-v1.log)
includes two failed assertions before the successful trials. FSEvents
reported the worker's private staging directory as well as the file.
The GPUI watcher treated a directory as a second relevant change.
The opted-in path now recognizes the worker's particular directory
shape inside a mod and still processes other paths in the event.
Directory names in this diagnostic have their random suffix masked.

On [Linux CI](https://github.com/moonframehq/moonframe/actions/runs/49728930325/job/153190607104),
the first matching event arrived 30,822 µs after submission, before
the worker receipt at 32,127 µs. The load took the full path. A reviewed
write moves the old file aside before publishing the new one, so reading
at the first event can see an absent file. The GPUI opt-in now groups
paths first and reads once on the background executor after the existing
settle interval. A deletion or a second destination still forces a full
reload. The timings above predate this change.

Both queues coalesce only equal destinations. Different mods or a
shell and mod together force a full reload. A superseding event can
also arrive after the window has taken the first ticket. The opt-in
path recovers with full reload in that case. GPUI clears obsolete
menu and shortcut claims only for owners that actually reinitialized.
The normal provider lifecycle and manual reload stay unchanged.

## Reproduce

Build both test executables from the repository root.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe --lib --no-default-features \
  --features markdown,alacritty,docs,messaging,studio --no-run
cargo test --locked -p moonframe-rune --lib --no-run
```

Copy each executable printed by Cargo to a scratch directory once.
For each pair run both commands on each executable, reversing them for
pairs two and three. Start with GPUI in odd pairs and Rune in even pairs.
Each command must run one test.

```sh
"$binary" explorer::review::ordinary --test-threads=1 --nocapture
"$binary" explorer::review::module_watcher --test-threads=1 --nocapture
```

The [fixed executable log](../scripts/explorer/raw/live/module-watch-repeat-v1.log)
preserves the emitted test records and result lines in order. Each
`run,Watch` marker gives pair, host and mode. The
[normalized table](../scripts/explorer/tables/module-watch.csv) converts
GPUI microseconds to nanoseconds and keeps Rune nanoseconds unchanged.
The [comparison table](../scripts/explorer/tables/comparisons.csv)
uses only this final run for `module-watch`. SHA-256 before and after
the run agreed for both copies.

```text
GPUI  aafe7dc0f1370ad72784936ea9c5227f261982b766b0d9b43f6944c8a6a47b24
Rune  4b6b9c51deca51a61780e9a53f713e34ec9b36ef0548b1c063e566394e161b1d
```

[Initial](../scripts/explorer/raw/live/module-watch-pairs-v1.log) and
[second](../scripts/explorer/raw/live/module-watch-second-v1.log)
campaigns also passed. Cargo rebuilt GPUI during each campaign.
Keep those records separate. The shared machine had other development
work in progress. Four pairs are enough to illustrate the timing
boundaries but insufficient for reliable tail estimates.
