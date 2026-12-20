# Does granting inspection change what reaches the guest screen?

15 December 2026. This experiment measures the cost of granting inspection
to an otherwise identical private read session. It does not issue ongoing
queries, hold a picked capture or run an edit. Both arms attach WindowAgent.
The [example launcher](../crates/moonframe-app/examples/window_agent.rs)
also appends “+ inspect” to the title in the enabled arm.

## What reached the screen

**No consistent warm-click penalty appeared in this small run.**
All 16 release processes passed the grant check and all 96 clicks reached
the opposite color. Enabling inspection was faster in 11 of 20 paired
warm clicks on GPUI and 10 of 20 on Rune. The median paired changes
were −0.3025 ms and −0.1395 ms respectively. This does not establish
equivalence. The Rune startup differences included one +101.076 ms pair.

[Raw guest timestamps and counters](../scripts/explorer/raw/live/presentation-release.jsonl)
and [derived statistics](../scripts/explorer/raw/live/presentation-release.csv)
include every attempted launch in the final series. The two arms used
the same binary per backend. Parallel development continued during the
builds, so the two hosts can include different revisions of shared code.
Compare grants within a host.

| Host and grant | Startup median, ms | First click median, ms | Warm median / p95, ms |
| --- | ---: | ---: | ---: |
| GPUI read | 369.955 | 51.099 | 45.0555 / 52.902 |
| GPUI read + inspection | 361.669 | 45.9575 | 40.782 / 51.495 |
| Rune read | 459.493 | 225.385 | 187.6365 / 210.078 |
| Rune read + inspection | 470.172 | 212.888 | 185.5495 / 221.436 |

| Inspection minus read, ms | Startup median | First click median | Warm minimum / median / maximum |
| --- | ---: | ---: | ---: |
| GPUI | −5.056 | −5.1415 | −16.113 / −0.3025 / +7.992 |
| Rune | +2.322 | −12.497 | −26.494 / −0.1395 / +31.516 |

Rune took substantially longer to reach the target color. This endpoint
includes any color interpolation and does not identify the first pixel
that began changing. The timings cannot attribute the gap to dispatch,
animation or rendering. All eight Rune launches logged “another Rune app
owns the native menu”. No menu input was part of the experiment. The
cause of the warning remains unresolved.

The idle columns below sum four short intervals per arm. The counters
advanced on every launch. They give no evidence of zero idle wakeups.

| Host and grant | Seconds sampled | Interrupt wakeups | Package idle wakeups |
| --- | ---: | ---: | ---: |
| GPUI read | 8.026718 | 52 | 45 |
| GPUI read + inspection | 8.050878 | 51 | 45 |
| Rune read | 8.026111 | 31 | 27 |
| Rune read + inspection | 8.038353 | 32 | 29 |

## What was timed

We reserved the isolated Moonframe macOS 27.2 (26B123) guest on an M4 Max,
four virtual CPUs, 8 GiB RAM and one 1280 × 720 point display at 2×.
The probe and both native applications ran inside the guest. The host
desktop received no clicks or capture requests. The probe keeps timing
and coordinates only.

The [Inbox fixture](../scripts/explorer/presentation/inbox.luau) uses a
10,000-row virtual list of numbered text rows. The first row changes from
magenta to green and back when clicked. Both hosts run the same Luau.
This exercises a real list update with a simple visible target. It
excludes provider delivery, scrolling and the heavier avatar and message
trees in the [large preview workload](window-large.md).

- **Startup** starts immediately before spawning a fresh process and ends
  at the first complete ScreenCaptureKit sample showing the initial marker.
  The probe starts first and requires a clear baseline. A new state and
  cache directory is used per launch. Reading the executable for its hash
  warms the filesystem. This is fresh-process startup with warmable caches.
  The marker proves visible content. It does not establish when input
  first became usable. The first click comes later.
- **Idle** follows one successful private `describe` reply. The driver
  checks the read grant, `inspection_enabled` and availability of
  `explain`. It allows one second to settle, then takes two
  `proc_pid_rusage` snapshots about two seconds apart for the child PID.
  The separate Darwin `rusage_info_v0` fields are `ri_interrupt_wkups`
  and `ri_pkg_idle_wkups`. Do not sum them. The capture stream stays
  active. No polling request or test input occurs between snapshots.
  These counters include other threads of the app. They cannot identify
  draws, classify sources or establish physical CPU package behavior.
- **Click** starts immediately before posting mouse down and up to the
  guest. Each event pair must produce the opposite color at the same
  coordinates. The probe checks that the process is frontmost and owns
  the top regular window there. It samples a 17 × 5 grid at four-point
  spacing in a 1280 × 720 BGRA stream without the cursor. A qualifying
  magenta sample has red and blue ≥190 and green ≤90 at every point.
  Green requires green ≥200 and red and blue ≤90. Startup requires two
  qualifying magenta grids at x = 640, offset vertically by eight points.
  The lower grid then tracks the clicks. After a response the
  driver waits 350 ms before another click. Timing uses the frame's
  display timestamp converted from Mach ticks to the same clock as
  `CACurrentMediaTime`, excluding callback delivery after that timestamp.

The first click is separate from the next five. Each run uses four
adjacent pairs per renderer with grant order balanced, a fresh process
per arm, six transitions per process and 96 transitions per profile.
Paired changes subtract read from inspection at the same pair and click
position. The median averages the two central samples. The p95 is the
nearest rank, the maximum for four starts and rank 19 of 20 warm clicks.
The 20 events share four processes. The experiment cannot isolate guest
scheduling or capture overhead. Comparing these durations with 8.33 ms
would not count missed frames. Keep [physical display clocks](physical-display.md),
[older Explorer controls](inspection-latency.md) and [headless editor
measurements](source-files.md) separate.

## What failed during calibration

The first ownership guard included system layers above the app, so it
refused to click. The final guard requires the frontmost PID and the
uppermost regular window at the target to agree. Seven [debug pilot
launches](../scripts/explorer/raw/live/marker-debug-pilot.jsonl) completed
before a GPUI transition timed out. Moving the grid away from the text to
the horizontal center passed both short calibrations. In the first
[release pilot](../scripts/explorer/raw/live/marker-release-pilot.jsonl),
one GPUI transition took 1,635.025 ms. The next launch timed out waiting
for a color change. A timeout cannot distinguish a missing click from a
delayed, unobserved or incorrect draw. Neither pilot enters the comparisons.

For both hosts, the probe now requests a color change every 16 ms on a
4 × 4 point nonactivating guest panel in the corner. It starts only
after the idle interval and 300 ms before the first click. This encourages
the VM to composite during input. It can change scheduling and capture
cadence, so the click results describe this observer configuration. The
timer period does not establish a refresh rate.

## Reproduce

Use only an isolated, already authorized VirtualMac with a clear desktop,
one display matching the dimensions above and no competing input. The
[Swift probe](../scripts/explorer/presentation/marker.swift) preflights
access and refuses to run outside a VirtualMac. It posts real mouse
events. Never launch this experiment on a personal desktop.

Build both executables from the repository root and copy each immediately.
The second build shares its output path. The initial Rune release link hit
the macOS argument size limit. A temporary clang wrapper moved the object
paths to a linker file list. The [equivalent script](../scripts/explorer/presentation/clang)
below locates the compiler with xcrun. No renderer source change was needed.

```sh
set -eu
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
dir=$(mktemp -d)
p=scripts/explorer/presentation
cargo build --locked --release -p moonframe-app --no-default-features \
    --features gpui,messaging --example window_agent
cp target/release/examples/window_agent "$dir/gpui"
cargo rustc --locked --release -p moonframe-app --no-default-features \
    --features rune --example window_agent -- -C linker="$PWD/$p/clang"
cp target/release/examples/window_agent "$dir/rune"
cp "$p/marker.swift" "$p/measure.py" "$p/series.sh" "$dir/"
cp -R crates/moonframe-app/examples/window_agent "$dir/app"
cp "$p/inbox.luau" "$dir/app/mods/inbox/main.luau"
mkdir "$dir/toolbox"
cp -R app/components app/style.luau "$dir/toolbox/"
```

Transfer just this staging folder to the dedicated guest. From inside
that folder in the guest, run the following. Do not run two series
concurrently. Retain stderr and insist on a successful exit.

```sh
set -eu
swiftc -O -parse-as-library marker.swift -o marker
./gpui --no-user --check
./rune --no-user --check
sh series.sh a > result.jsonl 2> errors.log
sh series.sh b >> result.jsonl 2>> errors.log
```

The [driver](../scripts/explorer/presentation/measure.py) records raw
microseconds, counter endpoints and the executable SHA-256 per process.
The [order](../scripts/explorer/presentation/series.sh) balances each
host's position. On any machine, run the [analyzer](../scripts/explorer/presentation/analyze.py)
on the copied result and test the archived runs without opening a window.

```sh
p=scripts/explorer/presentation
uv --no-config run --no-project python -B "$p/analyze.py" result.jsonl
uv --no-config run --no-project python -B -m unittest discover -s "$p" -p test_presentation.py
```
