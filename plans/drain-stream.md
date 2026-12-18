# Rune input during repeated searches

16 December 2026 · [Windows](../scripts/explorer/drain-stream/trials.csv) ·
[Actions](../scripts/explorer/drain-stream/events.csv) ·
[Raw data and reproduction](../scripts/explorer/raw/drain-stream/notes.txt) ·
[Offline replay](../scripts/explorer/drain-stream/report.py)

**All 192 official clicks arrived exactly once in order, 96 per build.**
The candidate reduced the window median dispatch time in all six pairs.
The first click of each burst benefited most. Under sustained work, the
candidate finished the median query later in four pairs and reached final
green later in five. Both builds returned to idle. Keep the ordered drain
experimental.

## Dispatch and completion

Six alternating baseline/candidate pairs of fresh guest windows. Each
window received two bursts of eight distinct clicks. Pooled event times
below are milliseconds from application mouse-up return. P95 uses nearest
rank. The last two rows instead use window medians from the last up post.

| Measure | Baseline | Candidate |
| --- | ---: | ---: |
| Actions / posted | 96 / 96 | 96 / 96 |
| Missing / duplicate / out of order | 0 / 0 / 0 | 0 / 0 / 0 |
| First decision stopped and waiting | 10 | 19 |
| Early actions | 0 | 19 |
| Shell dispatch median | 7.77 | 5.01 |
| Shell dispatch p95 | 20.37 | 16.40 |
| Shell dispatch maximum | 23.98 | 24.51 |
| Worker start median | 38.70 | 44.23 |
| Worker finish median | 81.89 | 90.17 |
| Last Metal commit | 567.14 | 601.92 |
| Sustained green capture | 585.85 | 611.93 |

Taking the difference within each block before the median gives **−2.59 ms
to dispatch and +9.77 ms to finish** for the window medians. Final green
was +31.83 ms. Candidate block 1 had the worst dispatch at 24.51 ms
on its first click. Its display link was already running and waiting.
The largest final green difference was +201.77 ms in block 2.

Pairing individual controls within blocks gives a second view. These
are descriptive subsets of the same six pairs. Negative values mean
earlier on candidate, in ms.

| Matched positions | Pairs | Dispatch | Worker start | Finish | Earlier dispatch |
| --- | ---: | ---: | ---: | ---: | ---: |
| All | 96 | −1.17 | −0.61 | +4.83 | 56 |
| Burst openers | 12 | −16.99 | −17.12 | −7.17 | 11 |
| Remaining clicks | 84 | −0.61 | +5.74 | +10.89 | 45 |
| Both stopped and waiting | 6 | −19.84 | −19.61 | −15.66 | 6 |
| Both running and waiting | 60 | +0.15 | +0.18 | +13.53 | 27 |

The candidate saw 129 stopped-link Wait checks after posting began. Of
those, 110 had an empty queue (86 with mask 512 and 24 with mask 576).
The remaining 19 had exactly one primary press and clear guard flags.
All 19 drained early. The other 77 releases first encountered a running
link, 68 Wait and nine Tick. Counting every restart as a press opportunity
would greatly overstate coverage.

## Why earlier dispatch has limited reach

Each action makes a single warmed process search and rank 327,680
synthetic titles. Median within-burst post spacing was 36.67 ms on base
and 36.75 ms on candidate. Median query work took 43.63 and 49.31 ms
respectively, including 43.11 and 48.78 ms of process CPU. A previous
query was still computing at 78 baseline sends and 80 candidate sends.
Up to three and four earlier responses respectively were still awaiting
flush return. Median dispatch-to-start time was 30.22 vs 38.58 ms.

A serial provider can therefore spend longer catching up than the input
path saves. Worker CPU time varied between runs. The comparison cannot
assign the completion difference to the patch. The earlier
[single-query study](drain-async.md) left the provider free before each
click. For a follow-up, vary arrival rate against the same measured
service time and keep every requested action. Dropping intermediate
commands would change the semantics being tested.

## Pacing and rest

From first posting through the start of the quiet gate, base recorded 465
display-link callbacks and 470 drawable commits, candidate 462 and 473.
Of 464 and 467 adjacent commit gaps, 233 and 226 were below the nominal
16.67 ms period. Minimums were 14.15 and 13.52 ms. Neither build produced
a gap below half a period. These are software submissions. The virtual
display and Metal hooks do not measure physical presentation.

The observer canceled its nonactivating compositor ticker after sampling
at least 1.5 seconds beyond the last up post. A 250 ms guard preceded a
separately timestamped idle interval of at least one second in each
window. Across **6.038 seconds per arm**, both recorded zero display-link
callbacks, opportunity checks and Metal commits. No other recorded Metal
events landed in that interval. The last display callback was a median
566.75 vs 601.45 ms after the last up post. This bounds observed activity
while the window remained open. The stream stayed attached, and general
CPU use and all run-loop wakeups were outside the idle check.

## Evidence and limits

- The [pinned pair](drain-window.md) ran unchanged, including the release
  example's opt-level 1 override and tracing. Only the candidate carries
  the ordered drain. No forced display-link errors or withheld ticks.
- The guest checked window ownership at each target. Distinct source IDs
  on both mouse events were recovered at the app and window. The
  [Luau shell](../scripts/explorer/drain-stream/main.luau) independently
  identified each control by hit testing and sent its position, sequence,
  ticket and topic. Replay verifies every press, shell send and settle,
  worker parent and origin, cumulative target prefix, 65,536 matches and
  top ten ranked IDs. All 12 windows reached exact green on the tagged
  capture. This confirms final state and per-request results. It cannot
  establish a visible frame for every intermediate response.
- Two additional pilot windows under heavier load also completed all 32
  actions. All attempts are retained. Official recording lasted 67.70 s
  with 52.54% host CPU busy and one-minute load between 33.20 and 69.60.
  The largest app receipt vs request clock-offset difference was 3.5 µs.
  A small virtualized sample, fixed query order and a single serial
  provider limit generalization.
- Thirteen offline tests check the original recordings, both derived
  tables and rejection of damaged evidence. Both tables reproduce
  byte-for-byte from an extracted explorer tree without the guest.
