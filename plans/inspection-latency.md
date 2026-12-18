# Matched Explorer input timing and the missing inspection control

15 December 2026. **These Explorer recordings have no inspection control.**
The [headless editor study](source-files.md#what-changed-in-time)
measures the first dirty frame inside each renderer. The later
[paired screen study](presentation-study.md) compares inspection grants
on a virtual list. At the time of the Explorer analysis the isolated
Moonframe VM was reserved by another session and later suspended. This
analysis uses three archived 10,000-file Explorer experiments. No new
application was built or launched for this analysis, and no desktop input
or capture was used.

The same endpoint is available for both renderers in all 144 recorded
openings. In the [reader study](reader-cost.md#what-reached-a-screen),
GPUI's updated build took **64.4935 ms** at the median and Rune's took
**50.0305 ms**. Matching on opening index and host order gives a median
GPUI minus Rune gap of **13.3725 ms**. The two windows were clicked in
sequence. Scheduling and guest capture are included.

## What the archived clicks show

[Source recordings](../scripts/explorer/raw/reader/vm) ·
[Matched observations](../scripts/explorer/raw/live/inspection-pairs.csv) ·
[All distributions](../scripts/explorer/raw/live/inspection-summary.csv)

The [two-window probe](../scripts/explorer/visible.swift) starts the clock
just before posting mouse down and up. It ends at the ScreenCaptureKit
display time of the first complete frame with over 3% changed pixels in
the blank child-name region. The peer must remain below 0.3%. All peer
fractions were 0.00000 at recorded precision. All 144 display times
equaled the corresponding sample presentation timestamps to the recorded
microsecond. The app and probe ran inside a macOS guest. This includes
the wait for visible names and excludes physical device and panel delay.

Each row represents 10 warm openings per host. Times are median / nearest
rank p95 in ms. With 10 values p95 is the maximum. The gap uses the
median of the paired differences. Every warm opening exceeded 8.33 ms.
This budget comparison cannot count missed refreshes.

| Experiment and build | GPUI | Rune | GPUI minus Rune |
| --- | ---: | ---: | ---: |
| [Worker replacement](window-attribution.md) before | 82.460 / 116.025 | 48.616 / 66.786 | 30.656 |
| Worker replacement after | 63.896 / 117.646 | 42.271 / 66.844 | 17.545 |
| [Native timing](host-latency.md) before | 110.378 / 151.804 | 47.5265 / 64.580 | 54.620 |
| Native timing after | 78.069 / 114.391 | 58.151 / 69.899 | 15.905 |
| Reader before | 73.084 / 120.089 | 49.4215 / 64.418 | 20.4945 |
| Reader after | 64.4935 / 118.418 | 50.0305 / 67.490 | 13.3725 |

The [benchmark profile](../scripts/explorer/perf.toml) optimizes the
relevant crates with debug assertions retained. Each experiment has its
own build pair. The controls have interaction tracing off. The reader
experiment also ran a display observer with incomplete coverage. This
analysis uses no display-link target counts. Keep these tracks separate
from each other, the [physical clocks](physical-display.md) and the
[headless preview timings](window-large.md).

## Why retain both orders?

The [analyzer](../scripts/explorer/inspection_latency.py) checks the
sequence before-a, after-a, after-b, before-b. GPUI goes first in batches
one and three, Rune first in two and four. Each matched row holds the
same zero-based opening in four recordings. For GPUI-first, compare
before-a with after-b. For Rune-first, compare before-b with after-a.
The CSV retains sample zero of each six-opening batch as a warmup.
Post times use guest uptime in µs. Visible times are elapsed µs.
The summary excludes warmups and computes each difference before taking
the median. Its negative and over-8,330 counts use signed values.

| After minus before, median ms | GPUI first | Rune first | Faster pairs out of 10 |
| --- | ---: | ---: | ---: |
| Worker replacement, GPUI | +4.623 | −12.294 | 5 |
| Worker replacement, Rune | −6.826 | +3.562 | 6 |
| Native timing, GPUI | −37.578 | −35.503 | 8 |
| Native timing, Rune | +14.297 | +4.503 | 4 |
| Reader, GPUI | −5.435 | −19.447 | 8 |
| Reader, Rune | +9.802 | −4.100 | 6 |

For three of six comparisons the sign changes. Each order has only five
warm pairs from one batch per build. Host order also changes which build
ran earlier. This cannot isolate an order effect or justify attributing
a small median change to a particular feature.

## How far startup and idle can be checked

Separate [worker](../scripts/explorer/raw/windows) and
[native timing](../scripts/explorer/raw/latency) traces preserve the
first files revision, before either host receives the first benchmark
click. The [trace extract](../scripts/explorer/raw/live/inspection-context.csv)
uses wall µs, checks request and generation 1 against the worker handling
the first click, then counts logged stages in the same two seconds
immediately preceding that click across both processes.

| Trace | Files worker start to apply, GPUI / Rune (ms) | GPUI records | Rune records |
| --- | ---: | --- | --- |
| Worker replacement | 210.221 / 39.323 | None | One observed draw |
| Native timing | 63.680 / 47.074 | One build entry | One poll entry and one observed draw |

These are single observations of provider work and logged activity.
The archives lack process launch and a shared first-usable-pixel marker.
Focus preparation can occur before the click. Trace coverage differs
between hosts and changed between studies. An empty trace cannot establish
zero draws or zero OS wakeups. There is no controlled idle interval.

## Reproduce without a desktop

From the repository root with Python 3, the following regenerates and
checks each CSV and exercises rejection of damaged recordings.

```sh
set -eu
out=$(mktemp -d)
for mode in pairs summary context
do
  uv --no-config run --no-project python -B scripts/explorer/inspection_latency.py "$mode" > "$out/$mode.csv"
  cmp "$out/$mode.csv" "scripts/explorer/raw/live/inspection-$mode.csv"
done
uv --no-config run --no-project python -B -m unittest discover -s scripts/explorer -p test_inspection_latency.py
```

For another [two-window run](../scripts/explorer/README.md#two-visible-windows-and-a-provider-restart),
pass the recording directory after `pairs` or `summary`. Use eight
`HOST-BATCH.txt` files and the same ABBA order. Check both probes exited
successfully and the last collapse completed before saving a run. The
text files only record openings. The analyzer rejects changed peers,
incomplete or reordered samples, mismatched display and presentation
timestamps and wall-minus-uptime drift above 2 ms. The optional `context`
mode needs the two traced worker lifetimes and both process logs.

## The paired test still needed

Use a dedicated, already authorized guest. Keep the same executable per
host, build profile, viewport, dataset and click endpoint. Record binary
hashes and granted capabilities. For a host with the same read-only
session in both arms, vary only the inspection grant. Verify the grant
through the session before measuring, keeping those requests outside
timers. Run a separate active-inspection arm with a fixed query cadence.
No archive above contains these arms. Repeat whole runs with reversed
starting order and retain per-batch results.

For startup, record process launch and first complete frame with usable
content on one monotonic clock, then confirm the first action succeeds.
Separate fresh processes from cold caches. For idle, let both windows
settle, stop input and sampling requests, then measure per-process OS
wakeups and frame counts over the same fixed interval. Repeat input
under a 10,000-row preview and recovery load, checking that the selected
row and edited pixels actually appear. Physical 120 Hz presentation
requires separate hardware evidence.
