# Where a winning update waits

14 December 2026. The [previous run](window-attribution.md) left two
unexplained intervals. GPUI took 14.517 ms from accepting a result to
finishing the element build. Rune took 13.5925 ms from publication to
acceptance. This experiment splits those intervals and checks a second
workload. The changes add passive observations. No Luau API, dependency,
scheduler, invalidation rule or frame demand changed.

## Updating two inboxes on the Mac

The [shared release benchmark](inbox-stages.md) times two 100,000-row
topics, rejecting an obsolete update, then installing the two winners
and restoring their anchors. There were 248 recorded replays across two
runs. For the repeat, after excluding the first sample in each batch,
both the full and isolated catalogues took about **6.60 ms** per pair.
Full view work accounted for a median 95.84% and 96.31% of those times.
The full catalogue's paired row refills took 0.173 ms at the median.
The view timer includes work around the script call, including conversion
and installation of the view tree. It does not establish how much time
the Luau VM itself used.

The first run overlapped compilation. Full-catalogue p95 went from
16.885 ms in that run to 6.955 ms in the repeat with our own builds
paused. Other machine activity was uncontrolled. Both datasets are in
the repository. Both runs used the same executable.

We also ran [the headless renderer tests](../scripts/explorer/controls/inbox-timing.sh)
in 48 fresh processes on the physical M4 Max, macOS 27.0.1, Rust 1.100.1.
Base is e71c10ef. Current uses the same test sources with just the host
runtime edits. Both use the [performance profile](../scripts/explorer/perf.toml)
and the [same timing patch](../scripts/explorer/controls/inbox-timing.patch).
We excluded the first of six samples in each batch. Both builds used
the same INFO or test-local paint logging, with the new runtime traces
disabled. Each number is one winning step, in milliseconds.

| Host and winner | Base median → current | Base p95 → current |
| --- | ---: | ---: |
| GPUI right | 4.927 → 4.805 | 5.536 → 5.469 |
| GPUI left | 4.865 → 4.8475 | 5.596 → 5.161 |
| Rune right | 3.6945 → 3.8195 | 4.479 → 4.159 |
| Rune left | 3.546 → 3.6635 | 4.008 → 4.129 |

These ranges overlap. The small Rune increases merit a repeat before
drawing conclusions. The [raw times](../scripts/explorer/raw/inbox-hosts.csv)
are elapsed microseconds. GPUI drains one held notification and runs
until the executor parks. Rune steps one frame and inspects CPU paint.
The right Rune step also rejects a stale result which GPUI drains
separately. Both wait for the gated left winner outside its timer. The
host tests differ in row content, observers, inputs and executor behavior.
Compare builds within a row. Neither measures the macOS window server.

See [GPUI delivery and build](gpui-build.md) and [Rune wake and drain](rune-wake.md)
for the independent trace checks. Each GPUI winner produced one build
and one painted scene. Two queued Rune publications produced one wake,
one drain and the second value. Both tests also check idle behavior.

## Clicking Explorer in the VM

Same fixture and 10,000 files as [the previous experiment](window-attribution.md).
Two visible processes, macOS 27.2 (26B123), four virtual CPUs and 8 GiB.
This time all binaries were outside their respective app directories.
The [archive](../scripts/explorer/raw/latency) includes raw logs, click
measurements and SHA-256 hashes. The [generated report](interaction-measurements.md#native-trace-controls-in-the-vm-post-to-visible-with-tracing-disabled)
includes warm counts, ranges and nearest-rank p95. Exclude sample zero
in each batch. Across all 76 openings, the peer region measured 0.00000
changed pixels as a fraction to five decimal places.

For the first 48 openings tracing was off. We ran Base, Current, Current,
Base, alternating which host went first. Each batch included a warmup
and five measured clicks per host. These post-to-visible times include
waiting for the window server in the guest.

| Host | Base median → current | Base p95 → current |
| --- | ---: | ---: |
| GPUI | 110.378 → 78.069 ms | 151.804 → 114.391 ms |
| Rune | 47.5265 → 58.151 ms | 64.580 → 69.899 ms |

The GPUI median fell and Rune's increased. Both ranges overlap.
The tails, host load and small samples make attribution to this change
uncertain. We have no evidence here of a reliable latency win. Repeat
Rune's control on an otherwise idle physical display before changing
frame policy. A virtual display cannot verify the 8.33 ms budget.

Next we enabled the [draw adapter](../scripts/explorer/upstream/README.md)
and restarted each worker between batches. All 16 openings joined a
unique click, worker revision and expanded draw. Six warm samples per
host gave the following results. Medians describe individual intervals,
so they need not sum to the median total.

* **GPUI** took 5.8765 ms from acceptance through element build, down
  from 14.517 ms in the prior experiment with different instrumentation.
  The previous value lies within this run's range. Applying the data
  took 1.9075 ms. Finishing delivery took 0.0155 ms. The gap to build
  entry varied from 0.103 to 12.216 ms (median 2.968), while element
  construction itself took 0.395 to 0.598 ms. Deferred work and frame
  scheduling can both fall in that gap. A larger split occurred *after*
  the platform draw callback. Three openings needed another 30.051 to
  30.478 ms for visible pixels, the other three 96.305 to 96.737 ms.
  This includes compositor and guest capture effects. Measure that
  boundary on hardware before trying to optimize element construction.
* **Rune** took 17.020 ms from publication to acceptance. Sending the
  event and reaching the wake marker took 0.006 ms, waiting until poll
  entry 16.9395 ms, reaching the drain 0.0625 ms and accepting 0.010 ms.
  All six polls began after the wake marker. Making the drain faster
  would leave almost the entire delay in place.

## Looking inside Rune

The [optional patch](../scripts/explorer/upstream/rune-frame-start.patch)
extends the existing frame report. We ran a separate pair of six-opening
batches, with a worker restart, the same dataset and GPUI still visible.
The [join](../scripts/explorer/latency.py) requires the frame report
between the winning build and its draw callback. It checks the window's
frame sequence and requires ordered timestamps through poll entry.
The monotonic observations are converted to approximate Unix microseconds
using a paired timestamp in the callback. Tiny differences include clock
sampling and rounding. The archive retains all structured events within
the twelve opening intervals for this run.

All twelve reports recorded two app events and two returns from a draw
attempt waiting for display pacing since the previous report. The ten
warm samples had these median intervals.

| Boundary | ms |
| --- | ---: |
| Provider wake marker to last app event | 0.0565 |
| Last app event to successful draw entry | 14.7475 |
| Draw entry to first drawable request | 0.0150 |
| First drawable acquisition | 0.0605 |
| Drawable acquired to poll entry | 0.0060 |
| Wake marker to poll entry | 14.8755 |

These are per-window observations. The last app event has no provider ID.
The two deferrals can belong to different draw attempts within that
interval between reports. Neither a dropped wake nor two skipped refreshes
follows from the count. In this VM, waiting for the successful draw
accounts for most of the time before poll. Bypassing the display link
could waste frames. Keep the patch optional and test on physical displays
before proposing a scheduling change.

## Recommendation

Split the shared full-view timer into script execution, row construction
and conversion, then measure a bounded reuse experiment on both inboxes
and Explorer. Preserve stale rejection, the independent anchor and the
zero-work idle tests. In parallel, collect actual display-link targets
and input-to-frame distributions on physical 60 Hz and 120 Hz displays.
The measurements give no reason to change the authoring language.

The [shared reader follow-up](view-cost.md) splits the timer and measures
the effect of reducing per-node work on both inboxes and Explorer. It
records why transparent reuse across arbitrary closures is still unsafe.
