# Which worker put those rows on screen?

14 December 2026. The [inbox experiment](native-inbox-attribution.md)
proved we could preserve position through a rebuild. This time we followed
a real click through replacement of the underlying provider. Explorer is
the workload. The invariant belongs to every Moonframe app that consumes
latest-only data.

## A bug outside the original workload

We held a notification from a real process provider publishing integer 1.
We changed its input to 2, called `Providers::restart`, accepted 2 from
the replacement, then drained the original notification. At d62e806d,
the old mailbox still returned `Some(Integer(1))`. It could overwrite
the newer value. The [regression](../crates/moonframe-providers/src/link_tests.rs)
now gets `None`. Both versions use the same process and message ordering.

The native workers already had cancellable revisions. An ordinary process
using `publish = "latest"` can publish without one. Each managed mailbox
now retains its run's existing stop flag. On drain it also checks whether
that run retired. The flag follows the mailbox through queued notifications,
even after the manager has dropped its handle. There is no global lookup,
extra lock or comparison between unrelated worker counters. This covers
pending latest-only deliveries. It does not revoke data already consumed
or change the deliver-every-event path.

## Three separate tests of the claim

1. [GPUI](gpui-window-restart.md) opened two main windows on the same Hub.
   The late joiner read the cached input. Local key presses remained
   independent. Draining the held, cancelled result after replacement
   caused zero extra evaluations or renders.
2. [Rune](rune-window-restart.md) gave two windows different click targets
   in one workspace. The native files provider restarted with request 2,
   generation 2 appearing on both sides. Only the replacement painted.
   The retired wake added zero evaluations. A label's animated bounds
   alone would have undercounted the visible glyphs.
3. A macOS VM ran one GPUI and one Rune process side by side, each with
   its own app copy and the same dataset. This measured real input,
   reload, render callbacks and visible ink. Only the headless tests
   deliberately delay a wake and exercise two windows sharing state.
   The live experiment checks the two processes separately.

## First visible names

We posted mouse down and up to the disclosure control for Entries, a
directory with 10,000 empty files. For each host the probe captured two
110 × 90 point regions in one stream. Opening required over 3% of target
pixels to change by more than 80 green levels from the closed background.
Closing required less than 0.3%. A peer change of 0.3% or more on a
sampled frame while awaiting either transition failed the run. All 64
recorded openings had a peer fraction of 0.00000 to five decimals.
This tests those regions only. It cannot exclude an invisible redraw.

The [raw controls](../scripts/explorer/raw/windows) have tracing disabled.
Base is d62e806d. Fixed includes the mailbox guard and dormant trace sites.
Both GPUI builds used the same optional callback implementation without
registering observers. Order was Base A, Fixed A, Fixed B, Base B. Host
order was GPUI first in batches one and three, Rune first in two and four.
We dropped the first of six openings per host and batch. Numbers are ms
from posting input to the first qualifying WindowServer frame.

| Host | Median before → after | p95 before → after |
| --- | ---: | ---: |
| GPUI | 82.460 → 63.896 | 116.025 → 117.646 |
| Rune | 48.616 → 42.271 | 66.786 → 66.844 |

With ten warm observations per build, p95 is the maximum. The ranges
overlap and the tails did not improve. Host activity was uncontrolled.
We have evidence for a correctness fix, insufficient evidence for a
speedup. The earlier Finder run used a different setup.

## How we checked attribution

The first traced pilot left the executable beside `app/`. GPUI treated
that as a shipped bundle and skipped watching. Dispatch 12 still belonged
to the first worker at request 13. We discarded the pilot. A second setup
also found a sibling fixture with an invalid width and failed to complete
a cycle. Placing executables in a separate bin directory let both hosts
read their own working directories. Editing each provider manifest between
batches then replaced the worker.

The [join](../scripts/explorer/windows.py) checks all 16 traced openings,
including warmups. It requires one Explorer enqueue, its receive and
matching worker, request, generation and dispatch from start through
application. A closed tree can be drawn before a worker answers. We use
the earliest matching draw with 10,001 logical rows, rejecting conflicting
expanded draws. The independent stream detects the names appearing. It
does not decode revision numbers from pixels.

| Host | Worker IDs | Requests in each batch | Dispatches for opens |
| --- | --- | --- | --- |
| GPUI | 4 → 21 | 2, 4, 6, 8 | 1, 3, 5, 7 then 9, 11, 13, 15 |
| Rune | 8 → 24 | 2, 4, 6, 8 | 1, 3, 5, 7 then 9, 11, 13, 15 |

Generations equalled requests throughout. Worker IDs are local to the
process. GPUI's Hub origin 0 and native window 4294967297 have different
namespaces. Rune supplies no numeric origin and the adapter labels its
main window. Keep one log per process.

Use the [generated tables](interaction-measurements.md#two-visible-windows-traced-across-a-restart)
for interval distributions. Excluding one warmup per lifetime leaves six
clicks per host. Rune spent a median 13.5925 ms from publication to
acceptance and GPUI 0.0510 ms. GPUI spent 14.5170 ms from acceptance
through build and Rune 4.1385 ms. These intervals include scheduling.
The slowest Rune sample spent 41.433 ms before enqueue alone. Do not sum
independent medians or mix traced timings with the controls.

## What remains uncertain

The probe brackets input with wall time and monotonic uptime. It uses
ScreenCaptureKit displayTime in Mach ticks for visible latency and keeps
presentation timestamps as a cross-check. Both agreed to the recorded
microsecond. App events use wall microseconds for the cross-process join.
Clock adjustments can invalidate that join. GPUI observes return from
platform draw, Rune the main frame-drawn callback. Neither callback proves
GPU completion. The callback-to-ink intervals include compositor, VM and
sampling effects. No physical scanout or 120 Hz claim follows.

Next, split publish-to-accept into wake request, UI-thread wake and mailbox
drain on both hosts. Check for redundant work between acceptance and view
build in GPUI. Repeat on hardware and with the inbox workload before
proposing scheduler changes upstream. Keep Luau as the authoring surface.

The [host timing follow-up](host-latency.md) separates those intervals
and repeats the inbox measurements on the Mac.
