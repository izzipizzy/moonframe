# Rune input on a fixed arrival schedule

17 December 2026 · [Windows](../scripts/explorer/drain-arrival/trials.csv) ·
[Clicks](../scripts/explorer/drain-arrival/events.csv) ·
[Bursts](../scripts/explorer/drain-arrival/bursts.csv) ·
[Commands, hashes and exceptions](../scripts/explorer/raw/drain-arrival/notes.txt)

**The candidate published the eighth reply 11.36 ms earlier on average
when every later request queued. With no queue, the eighth reply was
0.10 ms later on average.** These are differences between matched runs.
The first send also shifted in bursts with no early drain on the opening
click, so the experiment cannot attribute the full difference to the patch.

## Same deadlines, measured drift

Six blocks each ran four fresh Moonframe guest windows. For each service
duration, stock Rune and the [single-press candidate](input-drain.md)
ran back to back, each first three times. The two service targets also
alternated order. These were the pinned, instrumented release binaries
from [drain-control](drain-control.md). The guard was unchanged.

A separate Swift process set all deadlines from a single monotonic
timestamp after the initial marker and 250 ms settling delay. The
[first down](../scripts/explorer/drain-arrival/run.py) was due 30 ms
later. Each burst contained eight clicks 45 ms apart. Burst starts were
1.5 seconds apart. No worker or rendering completion changed a deadline.
The observer checked frontmost window ownership, posted to distinct Luau
targets and held each click for at least 12 ms. The driver omitted explicit
inter-target moves to exercise the single-press case from
[drain-identity](drain-identity.md).

Times below are milliseconds, pooled medians over 96 clicks per row
except nearest-rank p95. Drift is actual down post start minus deadline.
Observed within-burst intervals spanned 30.797–57.793 ms and the latest
official post was 16.615 ms late. The warm serial provider waited until
a per-job deadline before returning precomputed synthetic search results.
Overshoot is actual service minus that minimum.

| Build and target | Drift | Drift p95 | Service | Overshoot | Overshoot p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Stock 8 | 3.27 | 8.50 | 10.10 | 2.10 | 3.09 |
| Candidate 8 | 3.37 | 10.97 | 10.32 | 2.32 | 4.49 |
| Stock 65 | 3.27 | 10.40 | 70.06 | 5.06 | 6.83 |
| Candidate 65 | 3.41 | 10.93 | 70.09 | 5.09 | 6.48 |

## Dispatch and completion

Up starts at AppKit application mouse-up return. Post starts immediately
before posting down. Queue is time from shell send until the previous
provider response finished flushing, bounded below by zero. Handoff is the
remaining delay to service start. Finish precedes serialization and flush.
Publish ends at worker flush return. Due starts at intended down.

| Build and target | Up to send | Post to send | Queue | Post to finish | Post to publish | Due to publish | Due to publish p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Stock 8 | 10.63 | 30.48 | 0.00 | 41.12 | 41.18 | 43.78 | 59.55 |
| Candidate 8 | 1.44 | 20.60 | 0.00 | 31.99 | 32.09 | 36.82 | 50.30 |
| Stock 65 | 8.51 | 27.98 | 101.09 | 195.96 | 196.02 | 199.37 | 287.80 |
| Candidate 65 | 3.59 | 21.72 | 93.70 | 181.94 | 182.03 | 185.27 | 276.82 |

Pairing each window's median due-to-publish by block, the median candidate
difference was −6.42 ms at 8 ms (lower in 6/6) and −12.31 ms at 65 ms
(lower in 5/6). Each window contributed two bursts. Clicks within the
same window share one worker and scheduling history.

## What carried through to the last reply?

The table gives **mean candidate minus stock** in ms across 12 matched
bursts per target. Time starts at the first intended down. First send
includes its posting drift. Subsequent waiting counts gaps from a published
reply until the next shell send when positive. Handoff, overshoot and
flush sum across all eight jobs. Target time cancels. These components
add to the change in elapsed time before rounding.

| Target | First send | Waiting for sends | Handoff | Overshoot | Flush | Eighth publication | Earlier |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 8 | -9.70 | +6.26 | +1.00 | +2.43 | +0.12 | +0.10 | 6/12 |
| 65 | -11.83 | +0.00 | +0.27 | +0.07 | +0.13 | -11.36 | 10/12 |

At 8 ms the provider finished each job before the next send. At 65 ms
84/96 requests queued in each build. Every job after the opener was
already pending by the preceding publication. That left no gaps for later
sends to shorten. The opening send and accumulated service costs determined
when the eighth reply could flush.

At 65 ms, **none of the six first-burst openers drained early**, yet
their candidate sends averaged 8.31 ms earlier. All six second-burst
openers drained early, with sends 15.36 ms earlier and eighth replies
12.75 ms earlier on average. The first burst starts near launch and the
second follows a rest. Frame phase and scheduling remain uncontrolled.
A follow-up should match pre-click display-link state and repeat the
opening click after a longer idle period.

## Checks and limits

- All 384 official clicks reached both AppKit layers, produced one ordered
  shell send each and returned the expected ticket, lane history and
  ranking. Four separate pilot windows also completed. The slowest pilot
  post was 23.104 ms late. No windows were replaced.
- The candidate emitted 38 early marks at 8 ms and 24 at 65 ms.
  Of 62 early marks, 58 had a complete stopped Wait, single clear guard
  and press chain. All 61 observed release guards were single and clear.
  The recorded first decisions include 60 candidate restart waits and
  41 stock waits. Two missing decisions prevent using 60 as the denominator
  for 62 early marks.
- **Trace gaps.** Candidate block 1, 65 ms, click 10 lacked press entry.
  Blocks 2 and 4, 65 ms, clicks 16 and 12 lacked pace. Block 3, 8 ms,
  click 15 lacked guard, as did the corresponding pilot. The cause is
  unknown. The [replay](../scripts/explorer/drain-arrival/report.py)
  leaves the affected fields blank. It joins independent mouse-up, shell
  send, settled and worker records, and checks each early mark between
  shell settlement and the next mouse-up or end. No timings were imputed.
- All 24 windows ended green. Median time from last intended down to the
  observer callback for settled green was 494.58/478.76 ms at 8 ms and
  719.47/693.47 ms at 65 ms (stock/candidate). This is a final aggregate
  guest marker. It gives no per-click screen presentation time.
- No tracked commits, pacing polls or display-link ticks occurred in
  24.181 seconds of idle checks. The shortest active submission gap was
  8.849 ms. Guest AppKit clock checks differed from the request offset
  by at most 8 µs. Host busy averages during the three official batches
  were 30.5%, 32.3% and 25.8%. This virtualized run gives no physical
  refresh-rate guarantee.
- [Offline tests](../scripts/explorer/drain-arrival/test_report.py)
  verify the archived rows and re-create all three CSVs. Run
  `python3 -IB scripts/explorer/drain-arrival/test_report.py -v`.
  The report exposes `groups()`, `pairs()` and `burst_pairs()` via
  `runpy.run_path`. Summary durations are in microseconds.
