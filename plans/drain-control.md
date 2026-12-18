# Rune input with controlled worker service and pointer motion

16 December 2026 · [Windows](../scripts/explorer/drain-control/trials.csv) ·
[Clicks](../scripts/explorer/drain-control/events.csv) ·
[Motion](../scripts/explorer/drain-control/gestures.csv) ·
[Reproduction](../scripts/explorer/raw/drain-control/notes.txt) ·
[Failures and recovery](../scripts/explorer/raw/drain-control/attempts.txt)

**All 384 clicks arrived once in order. Only 12 of 192 candidate actions
drained early.** Of 42 releases whose first opportunity was a stopped
link returning Wait, 12 had a single press. The other 30 had two queued
actions and clear guard flags. This supports retaining the single-action
guard while testing mixed input upstream. The trace does not identify the
second item or establish that draining it would be safe.

## Service and queueing

The [stream fixture](drain-stream.md) ran unchanged on the pinned release
pair. A warmed process ranked the same synthetic issues before announcing
readiness. For each request it waited until a monotonic deadline 8 or 65 ms
after starting service and returned the precomputed answer. These are
minimum service durations. Median actual intervals between down posts
within bursts ranged from 44.65 to 45.53 ms across the four cells.

Times in ms, pooled medians over 96 actions per row. Dispatch, start and
finish use application mouse-up return. Queue is time from shell send
until the preceding response finished flushing, or zero if already done.
Handoff covers the remaining time to service start. Individual durations
add to finish, while medians need not.

| Build and target | Dispatch | Queue | Handoff | Start | Actual service | Finish | Queued | Early / restart Wait |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Base 8 | 9.21 | 0 | 0.56 | 9.78 | 10.14 | 19.69 | 0 | 0 / 19 |
| Candidate 8 | 8.90 | 0 | 0.42 | 9.32 | 10.16 | 19.45 | 0 | 3 / 22 |
| Base 65 | 8.98 | 88.80 | 0.10 | 97.46 | 70.06 | 167.23 | 82 | 0 / 18 |
| Candidate 65 | 8.41 | 82.57 | 0.13 | 91.09 | 69.77 | 159.64 | 82 | 9 / 20 |

Six matched blocks, four fresh windows each. Candidate minus baseline
within each block, then median of six differences in window medians.

| Service | Dispatch | Worker start | Finish | Earlier finishes | Final green |
| --- | ---: | ---: | ---: | ---: | ---: |
| 8 ms | −0.17 | −0.13 | −0.09 | 3 / 6 | −7.03 |
| 65 ms | −0.71 | −4.49 | −5.71 | 5 / 6 | −38.75 |

The fast service showed little consistent benefit. With slow service,
the first click in each burst had a paired median dispatch difference
of −7.65 ms, compared with −0.80 ms on later clicks matched by block
and lane. A head start can persist through a serial queue. Actual service,
post spacing and restart eligibility varied too. The largest deadline
overrun was 13.98 ms. Median worker CPU per job stayed below 0.09 ms.
These observations isolate a timed service workload and cannot predict
the cost of real ranking or attribute the entire difference to Rune.

Final green measures the first sustained exact-green capture callback
from the last up post. All 24 windows reached green. Per-click replay
checks native source tags, independent Luau hit targets, sequence,
provider parent and origin, ticket, cumulative lane prefix, result count
and all top ten IDs. The screen confirms final state only.

## Motion, cadence and rest

Four tagged mouse moves crossed controls between successive clicks.
AppKit and the window each received the same 777 of 1,440 tags. The
other 663 were unobserved at both layers. No delivered move was duplicated,
reversed or outside the interval between previous up return and next down
entry. Coalescing is possible. These probes cannot locate where tags
disappeared. This exercise covered pointer motion between clicks. Held
button dragging and cancellation belong to the separate runtime tests.

| Build and target | Display ticks | Metal commits | Minimum gap (ms) | Last commit (ms) |
| --- | ---: | ---: | ---: | ---: |
| Base 8 | 434 | 447 | 12.14 | 469.27 |
| Candidate 8 | 420 | 441 | 12.11 | 468.87 |
| Base 65 | 482 | 519 | 9.80 | 673.51 |
| Candidate 65 | 478 | 519 | 10.72 | 643.33 |

Counts span first down post to the idle gate. Last commit uses the median
from final up post. Some adjacent commits were closer than the nominal
16.67 ms period. None were closer than half a period. The observer stopped
its compositor ticker at least 1.5 seconds after the last post, then
allowed 250 ms before a one-second observation. Across 24.17 seconds of
idle observation there were zero display-link callbacks, pacing checks or
Metal commits. These are guest software timings. Physical scanout and
general CPU idleness were outside this measurement.

## Limits and reproducibility

The order reversed on alternating blocks, balancing which build ran
first within each service. Base occupied the outer slots and candidate
the inner ones. Host load varied considerably. The controller timed out
with exit 124 after 270 seconds including grant polling. All 24 original
guest records were recovered separately, with guest wall brackets spanning
136.36 seconds. The 238-second host sampler includes controller delay.
Host load ranged from 17.26 to 133.51, CPU busy time averaged 36.19%.
Maximum guest clock offset disagreement at input was 10 µs, at provider
readiness 6 µs, with 20.5 µs maximum bracket midpoint drift.

One initial pilot lost its launch reference before posting. The four
replacement pilot windows used an interior patch, as did all official
trials. Both pilot batches are retained separately. In block 3 candidate
8 ms one rejected non-press guard between bursts lacked a matching pace
stamp. Replay checks that exact diagnostic and its context before omitting
it from press validation. No admission was imputed or click excluded.
[Offline replay](../scripts/explorer/drain-control/report.py) verifies the
original evidence and reconstructs the three tables from the extracted
explorer tree.
