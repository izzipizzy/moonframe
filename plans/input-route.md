# Where Rune waited after a click

16 December 2026 · [Routes for all 60 launches](../scripts/explorer/input-route/routes.csv) ·
[Six matched blocks](../scripts/explorer/input-route/summary.csv) ·
[Earlier clicks](../scripts/explorer/input-route/prior.csv) ·
[Raw logs and hashes](../scripts/explorer/raw/input-route/)

**A recently active Rune window can defer the shell message until a
display-link callback.** In block 0, withholding one such callback added
16.87 ms from AppKit mouse-up return to shell send. A separate pilot
showed the same sequence. In the other five skip trials the message
had already been sent when the withheld callback arrived. Disabling
pacing globally is unjustified.

**The largest traced Rune delay came before mouse-down dequeue.** In
block 1 the guest took 149.37 ms from posting to the return of AppKit's
mouse-down poll, out of 153.75 ms to shell send. The run began with low
load and became heavily contended. The experiment does not identify the
cause of the pre-dequeue wait.

## What changed when we withheld one tick

Times in ms. The first three timing columns are relative to return from
application mouse-up. The last two start when the observer began posting.
A dash means no corresponding callback. The first launch group is a
separate pilot, excluded from all six-block estimates.

| Run | Rune mode | Withheld | First forwarded tick | Shell send | Post to send | Post to changed capture callback |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Match pilot | Trace | – | 20.59 | 20.98 | 33.06 | 43.60 |
| Match pilot | Skip | 20.49 | 38.26 | 38.68 | 52.22 | 62.50 |
| Match pilot | Fallback | – | – | 0.57 | 15.26 | 30.16 |
| Block 0 | Trace | – | 19.88 | 20.31 | 35.26 | 46.68 |
| Block 0 | Skip | 19.96 | 36.74 | 37.18 | 51.95 | 62.58 |
| Block 0 | Fallback | – | – | 0.64 | 14.25 | 29.54 |

In block 0 the first winit before-waiting callback began 0.530 ms
after up returned. It started the display link and returned without a
shell send. The next forwarded display tick entered at 19.877 ms.
A main-loop callback at 20.060–20.767 ms contained the send. In the skip
launch the main loop ran again at 29.328 ms after the withheld tick
without sending. The send followed the next forwarded tick by 0.442 ms.
In the fallback launch the first before-waiting callback contained the
send. The AppKit-only Rune control took 19.27 ms from up return to send.

The [probe](../scripts/explorer/input-route/Match.m) arms one skip
after forwarding window mouse-up. It returns success for the first
subsequent CoreVideo output callback without calling Rune. Fallback
instead makes display-link creation return an error throughout launch.
Both interventions apply only inside the disposable Rune process.
Fallback also changes the startup sequence, including the age of the
last submission. Treat it as a diagnostic. It is unsuitable as a fix.

## Full matched results

Six fresh launches per condition. Medians in ms. Dequeue and capture
are measured from posting. A negative signed up interval means the
message was sent within application mouse-up. Controls kept the prior
AppKit timing hook and identical pixel observer.

| Host and condition | Dequeue down | App down to up | Up return to send | Post to send | Changed callback | Stream display label |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Rune trace | 27.57 | 2.10 | 9.39 | 50.34 | 70.94 | 76.01 |
| GPUI trace | 9.84 | 0.55 | −0.40 | 10.25 | 42.80 | 51.37 |
| Rune skip | 30.70 | 2.01 | 11.23 | 52.35 | 62.44 | 74.05 |
| Rune fallback | 74.49 | 1.62 | 5.94 | 88.80 | 137.05 | 141.63 |
| Rune control | – | 0.59 | 3.91 | 54.90 | 65.30 | 76.10 |
| GPUI control | – | 0.60 | −0.48 | 23.25 | 62.60 | 70.15 |

Compute differences within blocks first. Rune trace minus GPUI trace
was +14.18 ms for mouse-down dequeue, +10.02 ms from up return to send
and +40.49 ms from post to send. Medians do not add. Across the six
blocks, skip minus trace from up return to send ranged from −20.88 to
+35.51 ms (median +7.80). Fallback minus trace had a median of +3.59 ms.
Five skips happened too late to affect dispatch. These aggregate
differences cannot estimate the cost of a tick.

The [host log](../scripts/explorer/raw/input-route/paired-load.jsonl)
covers 91.85 seconds on 16 logical CPUs. Busy ticks were 63.5% overall,
peaking at 81.8% between samples. One-minute load ranged from 5.98 to
78.25. A guest toolchain and file-count check also ran during the batch.
No cross-machine clock subtraction or attribution of load to particular
processes. Trace minus control for post to send was −14.35 ms on Rune
and −9.03 ms on GPUI. Instrumentation, run order and scheduling all
limit comparisons across launches. Six blocks cannot establish tails.

## Following the route

1. The same CGEvent poster issues down and up consecutively.
   We observe entry and return of the AppKit poll that dequeued each
   event. Queue insertion time is unknown. Poll duration includes any
   work and sleep inside the poll. The median gap from dequeue to
   application delivery was 66 µs for down and 21 µs for up.
2. Application and window sendEvent spans bracket both events. GPUI
   sent within window mouse-up in all 12 matched GPUI launches. Rune
   sent after application mouse-up returned in all 24 matched Rune
   launches. These are post-collection regression checks on the entire
   recording. No rows were filtered by ordering or speed.
3. In each of 18 additionally instrumented Rune launches we saw two
   main-thread CFRunLoopWakeUp calls inside each application down and up.
   This is consistent with winit delivering position and button events
   and coalescing redraw requests. The calls alone cannot identify
   individual Rust queue entries. The probe brackets winit's last-order
   before-waiting observer. It contained the shell send in 14 of 18
   launches. Four sends lacked an enclosing recorded observer. Their
   exact redraw path remains unresolved.
4. In winit 0.30.13, macOS view.rs queues mouse events and
   app_state.rs handles them directly unless already handling an event.
   queue_redraw wakes the loop. cleared drains pending redraws. A redraw
   can also arrive through handle_redraw. In Rune a8ca769,
   window/events.rs:487–513 handles the left button and requests redraw.
   window/draw.rs gates drawing on next_frame. In
   platform/display_link.rs, opportunity can admit an immediate rested
   frame when the last target has passed and 1.5 periods have elapsed
   since submission. A qualifying tick can also admit a frame.
5. Of the 12 paced Rune trace and skip launches, three had a forwarded
   tick between up return and send. They were the three with a prior
   Rune submission younger than 25 ms at up entry. This is a retrospective
   proxy using the roughly 16.67 ms guest cadence. We did not measure
   Rune's internal last target, period or exact opportunity decision.

**Connection to the earlier trace.** In [frame-submit](frame-submit.md),
seven of eight Rune clicks with that recent-submission proxy waited
16.03–23.61 ms after up returned, and one waited 3.62 ms. The four
older submissions waited 0.49–2.05 ms. In the earlier
[frame-delivery](frame-delivery.md) quiet run the four recent cases
waited only 3.60–5.19 ms. Submission age alone cannot predict the wait.
Those studies did not trace display callbacks.

For a candidate change, first expose the actual pacing decision and
queued pointer timestamps in a private Rune build. Test draining input
before a paced draw while retaining the submission cap, preserving
event order, drag semantics and redraw behavior. The present diagnostic
does not validate such a change. No renderer or dependency was edited.

## Replay and scope

[Run notes and commands](../scripts/explorer/raw/input-route/notes.txt)
include every pilot, the guest stage and the exact linker variants.
Only the final matched pilot and paired batch had the working CoreVideo
hooks. Earlier pilot mode names describe attempted interventions.

Run from the checkout or extracted benchmark kit.

```sh
s=scripts/explorer/input-route
python3 -IB "$s/report.py"
python3 -IB "$s/report.py" --routes
python3 -IB "$s/report.py" --prior
python3 -IB "$s/report.py" --load
python3 -IB "$s/test_report.py" -v
```

The default report and campaign() use µs. groups() returns per-block
metrics. The separate historical CSV reads the original two hashed
studies. Capture callback means receipt of the first changed 85-point
patch. Display time is stream metadata. Physical presentation remains
unknown. No Metal stripe was used here. Guest wall/monotonic conversion
had a maximum 275 µs bracket, 116.5 µs drift and 6 µs discrepancy at
AppKit receipt in the main run.
