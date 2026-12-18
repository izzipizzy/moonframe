# Does earlier Rune input advance background work?

16 December 2026 · [Trial rows](../scripts/explorer/drain-async/trials.csv) · [Raw data and reproduction](../scripts/explorer/raw/drain-async/notes.txt) · [Replay](../scripts/explorer/drain-async/report.py)

**Yes, for this warmed search action on short clicks.** In six matched blocks,
the candidate started useful computation a median 23.56 ms earlier and
finished 28.03 ms earlier from AppKit mouse-up return. In five of those
blocks both builds initially waited. The candidate alone dispatched in
that wait. The worker published its answer before Rune admitted a frame
on all five early deliveries. Long holds never triggered early delivery
and showed no consistent gain.

## Measurements

Six launches per cell. Times below are medians in ms after application
mouse-up returned. Commit means the Metal submission tagged on the first
changed patch. Capture is entry to the corresponding ScreenCaptureKit
callback. Green is the callback for sustained exact green after animation.

| Build and hold | Wait | Early | Shell send | Search start | Finish | Commit | Capture | Green |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Base 12 ms | 6 | 0 | 25.16 | 25.63 | 40.18 | 50.37 | 60.57 | 493.59 |
| Candidate 12 ms | 5 | 5 | 1.10 | 1.72 | 11.96 | 13.27 | 20.02 | 435.37 |
| Base 55 ms | 0 | 0 | 1.13 | 1.57 | 13.95 | 24.05 | 34.87 | 467.03 |
| Candidate 55 ms | 0 | 0 | 1.32 | 2.20 | 16.75 | 30.57 | 43.10 | 487.48 |

Candidate minus baseline within each block, then median, in ms. Negative
values mean earlier. The subset leaves out the one asymmetric restart.

| Hold | Pairs | Send | Start | Finish | Commit | Capture | Green |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Short, all | 6 | −23.75 | −23.56 | −28.03 | −38.38 | −40.39 | −51.01 |
| Short, both waited | 5 | −23.76 | −23.57 | −28.29 | −44.50 | −48.39 | −51.21 |
| Long, all | 6 | +0.09 | +0.34 | +2.32 | −0.29 | +0.31 | +19.75 |

Search started, finished and reached the observer earlier in all six short
pairs. On long holds the corresponding counts were three, two and three.
The short send-to-search interval actually grew by a paired median 0.12 ms.
Compute time itself varied (paired median −4.03 ms short and +2.31 ms long).
The intervention can advance dispatch. These differences do not establish
an improvement in ranking speed or explain the full completion delta.

## What the early path did

1. A fresh Moonframe window launched a real local Python process provider.
   It prepared 81,920 synthetic issue titles and published its PID ticket.
   The Luau shell then showed magenta. After 250 ms the observer checked
   the guest foreground window and posted a click with a requested 12 or
   55 ms hold.
2. The [Luau action](../scripts/explorer/drain-async/main.luau) sent a
   render query and ticket to the provider. The pinned Rune adapter calls
   `forward_ready` after dispatch when all target providers are running.
   Every recording contained one press, one shell send, one settle and
   one worker request from shell. The worker parent matched the window PID.
3. The [worker](../scripts/explorer/drain-async/worker.py) stamped the
   completed stdin read, decoded the request, timed filtering and ranking,
   then published the count and top ten IDs and recorded flush return.
   Replay checks the query, ticket, all ten ranks and 16,384 hits. The view
   only switched to green on a matching ticket, count and boundary IDs.
4. All five early short presses had a single queued event and clear guard
   flags. After flush, an off-main-thread CFRunLoopWakeUp followed in
   43–64 µs, then a main-thread wake. Rune returned Now 338–489 µs after
   flush. The trace cannot identify the waking caller. All six short
   baselines instead received Tick before dispatch. The ordering is
   consistent with useful work overlapping a wait and a subsequent
   opportunity check accepting a rested surface.
5. In those five candidate windows the first post-up commit carried the
   result transition, 7.75–14.45 ms before the first recorded post-up
   display-link callback. Its gap from the preceding commit was
   27.00–34.60 ms. Every other launch had at least one intervening
   submission. The ordinary opportunity check remained in place. Later
   animation commits could be closer than the nominal 16.67 ms period,
   reaching 10.92 ms on the candidate. This is no general cadence guarantee.

## Limits and counterexamples

Short candidate block 5 posted a 15.91 ms gap. AppKit delivered the two
events just 1.51 ms apart, with no intervening commit. Rune admitted Now
immediately, so this trial offered no early drain. From before posting
down, start was 79.34 ms versus 49.96 ms on base. Keeping this block, the
short paired medians from posting were −22.27 ms to start, −24.61 ms to
finish and −38.05 ms to capture, earlier in five of six. Long paired
medians from posting were +6.23, +8.63 and +26.75 ms, earlier in only two
of six. Delivery variability matters when judging end-to-end latency.

The unchanged [drain-window builds](drain-window.md) use a release profile
with an opt-level 1 override on the final example, tracing, and a tagged
Metal observer. A background macOS guest ran four pilots and six balanced
blocks of four fresh launches. No forced start errors, withheld ticks or
pacing bypass. Host CPU busy time was 53.3% over 48.49 s with one-minute
load between 15.83 and 25.37. The largest clock discrepancy at worker
ready was 7 µs, and anchor drift reached 24.5 µs. Stream display labels
sometimes follow callback entry. Neither measures physical scanout.

Keep the patch experimental. The earlier [immediate color action](drain-window.md)
had no consistent capture gain. This study adds one warm process job,
whose completion can coincide with a new opportunity. Vary job duration
and test cold provider startup before generalizing. All pilot and official
launches are retained. Offline replay verifies both batches and reproduces
the CSV without a VM, Cargo or access to a checkout.
