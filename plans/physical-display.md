# Physical display timing for Explorer

On 14 December 2026 the M4 Max running macOS 27.0.1 (26A434) delivered
**120 Hz Core Video targets on both active displays**. All 3,601 callbacks
entered before their own targets. This establishes the cadence available
to a separate observer. We still lack physical GPUI and Rune
post-to-visible times. Keep the [VM host results](host-latency.md) separate.

## What arrived

The first preflight saw only the built-in display. A second display was
active by the smoke test and at both ends of the 15-second run.
Its physical type is unknown. Screen capture, event posting
and Accessibility checks all returned false. No app window, input, pixel
capture, permission request or display change was needed. Other machine
activity was uncontrolled. Running a display link can itself influence
power use and refresh behavior.

The [raw CSV](../scripts/explorer/physical/targets.csv) includes every
callback in the run. Each cell below gives minimum / median / nearest-rank
p95 / maximum, rounded half up. There are 1,800 and 1,799 adjacent
intervals respectively.
Lead uses all 1,801 and 1,800 callbacks.

| Quantity | Built-in, display 1 | Display 3 |
| --- | ---: | ---: |
| Target spacing, ms | 6.243 / 8.333 / 8.336 / 8.339 | 8.327 / 8.330 / 8.330 / 8.331 |
| Reciprocal target spacing, Hz | 119.912 / 119.999 / 120.057 / 160.176 | 120.029 / 120.042 / 120.042 / 120.093 |
| Callback entry spacing, ms | 5.729 / 8.333 / 9.032 / 9.336 | 7.354 / 8.330 / 9.031 / 9.416 |
| Entry to its target, ms | 9.484 / 11.563 / 12.275 / 12.484 | 11.397 / 11.559 / 12.264 / 12.482 |

The nominal clocks were 24,000,000 video units per second with periods
of 200,000 and 199,930 units. For each consecutive pair we counted
`(video₂ − video₁) / period − 1` missing opportunities. **Zero on both.**
This checks only interior gaps. The first and last callbacks can differ
by a slot between displays because the links start independently.
A late entry means the handler began at or after its output target.

The built-in target spacing shrank to 6.243 ms at index 139, with a
single video step. Its reciprocal does not establish a 160 Hz panel
refresh. Likewise the roughly 9 ms p95 callback spacing does not prove
a dropped frame. These are predictions and thread timings. No host frame,
drawable, compositor presentation, scanout or light output was observed.
GPUI 0.3 can pace a window via its view's CADisplayLink. Rune at a8ca769
uses its own CVDisplayLink. Neither host's callback timing can be inferred
from this independent observer. No 60 Hz mode was tested.

## Reproduce without touching the desktop

From the repository root on a Mac with Swift 6 (tested with 6.4.2),
run the [standalone probe](../scripts/explorer/physical/display.swift).
It uses the deprecated Core Video API for simultaneous per-display
[output timestamps](https://developer.apple.com/documentation/corevideo/cvtimestamp)
and nominal video periods without a window or application event loop.
Expect macOS 15 deprecation warnings. The optional preflight only queries
access. The sampler runs for 1 to 120 seconds regardless of those grants.

```sh
cd scripts/explorer/physical
out=$(mktemp -d)
swiftc -swift-version 6 display.swift -o "$out/display"
"$out/display" --preflight
"$out/display" 15 > "$out/links.csv"
python3 -B analyze.py "$out/links.csv"
python3 -B analyze.py targets.csv
python3 -B -m unittest -v test_display
```

Each callback records Mach entry ticks and Core Video's now and output
timestamps into a bounded per-display buffer. Printing starts after stop.
Convert host ticks to µs by multiplying by `numer / (1000 × denom)`.
The video clock has its own scale. The CSV retains validity flags, rate
scalar and a Unix µs anchor paired with Mach origin. The
[analyzer](../scripts/explorer/physical/analyze.py) rejects missing rows
or displays, inconsistent metadata, invalid timestamp flags, clocks that
go backwards or repeat and fractional video steps. Discard runs spanning
sleep or reconfiguration even if the endpoints match.

## Paired host protocol for a dedicated test Mac

This separate experiment **posts real clicks and reads screen pixels**.
Use only an explicitly authorized, already provisioned test session with
one active display, no private content and no competing desktop activity.
Stop if permissions or geometry are uncertain. The whole rectangle
between both regions must be safe to sample. Use separate existing 60 Hz
and 120 Hz setups and record mode, power state, OS, build and dataset.

1. Use the [Explorer fixture and two-window procedure](../scripts/explorer/README.md#two-visible-windows-and-a-provider-restart)
   with 10,000 files, matching builds and both hosts fully visible. Use
   the **paired** mode of [visible.swift](../scripts/explorer/visible.swift)
   with fresh disclosure and blank-row coordinates in points on this
   screen. Never reuse guest coordinates blindly. Verify the peer stays
   closed and both regions are empty before each batch.
2. Start a fresh 30-second link recording for each six-cycle batch.
   Wait one second, then run the calibrated paired probe once while
   recording continues. Keep the target active. Require a successful
   exit from both probes and a final collapse. Keep separate files by
   host, build and batch. Alternate host order and run before, after,
   after, before. Repeat without the link probe to check observer cost.
3. From the same script directory, run
   `python3 -B analyze.py links.csv --pairs gpui-before-a.txt > gpui-before-a.csv`
   with the matching files for each batch. Retain all six openings.
   Exclude sample zero from per-host warm median and p95. Report counts,
   ranges and peer fractions. Keep separate traced batches for the
   [draw join](../scripts/explorer/windows.py), keyed by host, batch
   and posted timestamp. Never align the archived guest logs to this Mac.

The join checks the wall-to-uptime offset within 2 ms as a guard against
unrelated runs. Use uptime for all interval math. It requires one display,
no missing slots and target coverage around every click. The paired reader
checks ordering, target ink and peer stability. For each opening it counts
recorded targets in (post, first changed capture display time], reports
time to the next target after posting and brackets the changed sample
between targets. Values round to µs, so ties near boundaries are ambiguous.
ScreenCaptureKit display time measures a captured change. The count does
not identify which target presented a frame. Physical input-device delay
and photon latency would require independent hardware observations.

The [tests](../scripts/explorer/physical/test_display.py) exercise real
clock data, damaged copies, boundary arithmetic and rejection of the
unrelated GPUI and Rune logs. The [single-display VM experiment](reader-cost.md#what-reached-a-screen)
subsequently verified live joins for both renderers, along with rejection
of incomplete recordings. Physical host latency remains unmeasured.
