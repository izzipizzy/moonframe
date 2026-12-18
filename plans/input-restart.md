# Rune input after a recent commit and a stopped display link

16 December 2026 · [All launches](../scripts/explorer/input-restart/routes.csv) ·
[Paired results](../scripts/explorer/input-restart/summary.csv) ·
[Eligible pairs](../scripts/explorer/input-restart/matched.csv) ·
[Raw evidence and commands](../scripts/explorer/raw/input-restart/)

**The stopped-link case reproduced in all six short Rune controls.**
The application submitted a drawable between mouse-down and mouse-up,
then stopped its display link. When the restart attempt came less than
25 ms after that commit, the shell message followed a forwarded tick.
In the five blocks where both arms reached that state, declining one
restart moved the message earlier by a paired median of **23.21 ms**
from mouse-up return. The first changed capture reached the observer
**17.35 ms earlier** by the same measure.

**Do not ship the fallback.** Every one of the five declines put the
changed commit less than one nominal refresh after the previous commit.
The result supports testing an earlier input drain with the renderer's
existing submission pacing preserved.

## Following the same gesture to the screen capture

The previous [input-pacing](input-pacing.md) study found a correlation
between submission age and dispatch. Here, a separate guest observer
waited 250 ms after detecting the marker, then posted down and up with
a requested gap of 12 ms or 55 ms. Separating the events allowed the
down event to produce a fresh frame. Actual AppKit delivery intervals
varied. We reconstructed the state **at the start attempt** for each
launch, independently of the requested duration.

- The [probe](../scripts/explorer/input-restart/restart.py) combined the
  prior CoreVideo timing hook and the [Metal stripe](frame-submit.md)
  in the same process. It recorded the last forwarded Metal commit and
  whether the most recent successful display-link operation was a stop.
- The targeted condition, called gate in the CSVs, returned an error
  for only the first start after forwarding window mouse-up, and only
  within 60 ms, with a stopped link and a commit less than 25 ms old.
  This exercises the existing immediate-frame fallback in Rune
  a8ca769, platform/display_link.rs, DisplayLink::next_frame.
  It changes no startup or display-link creation behavior.
- The trace control forwarded all calls. A second control, skip,
  withheld the first display callback after forwarding window mouse-up.
  The long gesture tested the same gate with an older commit. GPUI
  supplied a short-gesture reference with the same color observer,
  AppKit receipts and tagged Metal calls.
- All 36 main launches had one ordered down/up pair at application and
  window scope, one shell send and one settle. GPUI sent within window
  mouse-up. Rune sent after application mouse-up returned. Replay
  checked every recorded restart against the history of commits, starts
  and stops. These order checks were applied after collection to the
  complete logs.

For each of the 15 eligible Rune launches, a Metal commit landed after
application down entry, then the display link stopped before up entry.
The last unchanged capture carried that commit's tag. The first
changed sample carried the next tag. All five targeted declines were
followed by shell send, settle, the changed commit, and a successful
restart in that order. The six eligible traces and four eligible skips
sent after the first forwarded tick following up. Neither the gate
nor this fixture tests drag, repeat clicks, IME or general input order.

## Five pairs with eligible restarts in both arms

All values in ms. Blocks 0–4 met the same predicate in the two short
arms. The first four rows start at application mouse-up return.
Compute the difference within each block before taking the median.
The post origin begins before posting mouse-down.

| Interval | Trace median | Gate median | Median gate minus trace |
| --- | ---: | ---: | ---: |
| Up return to shell send | 24.52 | 1.21 | −23.21 |
| Up return to changed commit | 25.06 | 1.77 | −23.25 |
| Up return to changed capture callback | 36.74 | 18.01 | −17.35 |
| Up return to changed stream display label | 48.83 | 30.67 | −17.26 |
| Shell send to changed commit | 0.49 | 0.51 | −0.03 |
| Previous commit to changed commit | 33.34 | 13.44 | −21.02 |
| Changed commit to following commit | 16.45 | 20.61 | +4.09 |

The observer received the change earlier after up in five of five
pairs, with improvements from 3.54 to 80.19 ms. From mouse-down
posting, four of five improved, with a median improvement of 7.87 ms.
One changed capture arrived 0.80 ms later. The timing difference is
largely ahead of shell send. There is no comparable reduction in the
work from send to the linked commit.

### The spacing tradeoff

The callback period fields reported 400000 / 24000000 seconds, or
16.667 ms. The tagged commits below are consecutive submissions.
The last column is the difference between the stream labels on the
last unchanged and first changed samples for the gate. The two
samples were linked by the IDs written to the actual drawables.

| Block | Trace commit gap | Gate commit gap | Next gate commit gap | Gate adjacent capture labels |
| --- | ---: | ---: | ---: | ---: |
| 0 | 33.344 | 12.329 | 18.113 | 16.667 |
| 1 | 48.913 | 9.015 | 22.046 | 16.666 |
| 2 | 40.932 | 13.436 | 20.609 | 16.667 |
| 3 | 30.888 | 15.842 | 23.088 | 16.667 |
| 4 | 30.589 | 13.698 | 15.529 | 16.667 |

The gate undercut nominal spacing on all five transitions. Block 4
also had a subsequent gap under one period. None of the other 25
main Rune launches undercut it on the transition to the changed
commit. Software calls can occur on either side of a refresh boundary.
The nominal period provides a reference for their spacing. The Metal drawable present-call gaps in the five gate
cases were 9.29–15.89 ms. All five preserved both tags in the capture.

**Physical presentation gaps are unknown.** None of the 30 changed Rune
drawables in the main run had a recorded presented handler. One GPUI
handler ran and returned zero. The adjacent pairs therefore lack usable
Metal presentation timestamps. A display label belongs to the capture
stream and a callback records observer receipt. Neither establishes
scanout, queue depth or whether a physical display would drop a frame.

## Full schedule and controls

Four exploratory launches ran during other builds and are retained as
block −1. They do not enter either summary. After the coordinated
pause, six balanced blocks each ran six fresh processes. Each condition
visited every position and every ordered neighbor pair occurred once
within blocks. All 36 launches remain in the primary comparison.

| Condition | Eligible | Up to send | Up to commit | Up to capture callback |
| --- | ---: | ---: | ---: | ---: |
| Rune trace, short | 6/6 | 24.36 | 24.88 | 36.48 |
| Rune gate, short | 5/6 | 1.23 | 1.78 | 19.60 |
| Rune skip, short | 4/6 | 35.74 | 36.46 | 53.65 |
| Rune trace, long | 0/6 | 1.28 | 1.78 | 25.65 |
| Rune gate, long | 0/6 | 1.09 | 1.71 | 15.83 |
| GPUI trace, short | – | −0.51 | 0.80 | 28.23 |

These medians are in ms from application mouse-up return. The negative
GPUI interval reflects its synchronous send. In block 5 the gate arm
had no intervening down commit and its prior commit was 258.05 ms old
at restart, so the gate did nothing. Across all six short pairs the
median differences were −22.37 ms to send, −22.45 ms to commit and
−16.45 ms to capture callback. Starting at mouse-down posting the
paired callback difference was −5.36 ms.

No long gate fired. Its paired difference from long trace was −0.006 ms
to send and +0.086 ms to changed commit. In the four eligible skip
pairs (blocks 2–5) withholding a tick increased the median paired
time to send by 17.56 ms and time to commit by 17.47 ms. This opposite
effect strengthens the evidence for a callback-dependent wait. Actual
prior ages and startup conditions still differ across processes.

## Limits and next experiment

The host was shared. Busy ticks measured 60.0% over 39.91 s in the
first batch and 64.0% over 44.90 s in the second, compared with 69.3%
during the pilot. The one-minute load average was still 102.82–332.30
during the main run. This was a coordinated build pause with appreciable
background work. Small samples and variable pre-up and observer delays
limit any estimate of end-to-end latency.

The hook adds work, including a stripe blit, and disables framebuffer-only
mode on the layer. The separate observer also waits on its own callback
queue between posts. Guest clock calibration had at most a 45 µs bracket,
10 µs discrepancy at AppKit receipt and 100 µs drift across each main
launch. Recalibration at mouse-up preserved all Rune tick orderings.

The pinned binaries do not expose an independent input-drain entry
point. The intervention advanced both dispatch and rendering. For
upstream Rune, test draining ordered pending input once when restarting
after a recent submission, leaving drawable acquisition and commit
behind the existing opportunity check. Verify that the next normal frame
cannot deliver the same input twice. Measure commit spacing and capture
order again with long gestures and continuous motion. No production
code, dependency version or renderer policy changed here.

## Replay

[Run notes and commands](../scripts/explorer/raw/input-restart/notes.txt)
cover guest setup and record layouts. Use the checkout or an extracted
kit with the prior studies. groups() yields full condition and paired
per-block metric dictionaries in µs. campaign() summarizes them.
matched() separately compares pairs satisfying the restart predicate in
both arms. routes() includes the pilots and all per-launch observations.

```sh
s=scripts/explorer/input-restart
python3 -IB "$s/report.py"
python3 -IB "$s/report.py" --routes
python3 -IB "$s/report.py" --matched
python3 -IB "$s/report.py" --load
python3 -IB "$s/test_report.py" -v
```
