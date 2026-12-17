# First clicks and Rune display pacing

16 December 2026 · [Per-click data](../scripts/explorer/input-pacing/routes.csv) ·
[Paired distributions](../scripts/explorer/input-pacing/summary.csv) ·
[Raw records](../scripts/explorer/raw/input-pacing/) ·
[Field guide](../scripts/explorer/raw/input-pacing/notes.txt)

**Rune sometimes waited for the display link before sending the Luau
message.** Seven of the 32 normally paced or single-tick-skip launches
had a submission less than 25 ms old at mouse-up. In all seven the
message followed a forwarded tick by 0.45–0.82 ms. In all 25 older
cases the message preceded the next forwarded tick by at least 10 ms.
The seven took another 0.33–0.54 ms from send to Rune's submission marker.

The strongest lead is the **restart of a stopped display link after a
recent submission**. Compare the two normal trace rows below. They have
similarly recent previous frames, but different link states. An earlier
message alone does not guarantee earlier pixels.

## What the interventions showed

The [guest probe](../scripts/explorer/input-pacing/pacing.py) extended
the earlier [input-route](input-route.md) hook. We kept the release
pair and pixel observer byte-identical. Each launch ran the same
synthetic Luau window with one click and no user configuration.

In the main experiment, among cases with a submission younger than
1.5 nominal refresh periods, the following intervals start at return
from application mouse-up. The last two columns are medians in ms.
The link column gives the last observed successful CoreVideo operation
before application mouse-up entry.

| Rune condition | Link | n | Range to send, ms | To send | To changed capture |
| --- | --- | ---: | ---: | ---: | ---: |
| Trace | Started | 2 | 2.56–7.11 | 4.84 | 16.24 |
| Trace | Stopped | 2 | 17.36–19.87 | 18.61 | 31.19 |
| Skip one callback | Stopped | 3 | 35.07–42.13 | 36.95 | 49.66 |
| Decline one start | Stopped | 2 | 0.95–58.43 | 29.69 | 56.60 |

These are observed subgroups. Each launch used a fresh process, so
neither link state nor submission age was held identical across hosts.

**Skip** withholds the first display callback after forwarding window
mouse-up. Only three of 16 skips preceded send. Those three sends came
17.15–17.48 ms after the withheld callback, following the next forwarded
tick. All three were recent and stopped. The other 13 skips came too
late to delay that message. For this reason the paired aggregate for
skip cannot estimate a general cost per tick.

**Once** declines only the first attempted display-link start within
60 ms of forwarding window mouse-up. It exercises Rune's immediate
fallback in a private process without altering link creation or startup.
In 14 of 16 launches this intervention fired. All 14 sent 0.24–2.00 ms
after the decline and successfully started the link again within
0.71–4.07 ms. Two early launches had a prior start and no decline.
Both remain in their assigned group.

Block 0 gives a useful comparison. All three early Rune clicks had
recent submissions and a stopped link. Declining a start cut the
interval from up return to send from 19.87 to 0.95 ms. The changed
capture arrived at 16.19 ms instead of 31.38 ms after up return. The
skip launch took 35.07 ms to send and 46.81 ms to the changed capture.
The other recent decline was very different. In block 6 a delayed
click arrived 10.64 ms after a submission. The start attempt itself
came 57.54 ms after up returned. Declining it could not recover the time
already spent. No general speedup follows from these two observations.

## Matched launches

Four separate pilot launches checked hook operation. Eight main blocks
of eight launches then covered every condition in every position, with
every ordered pair of immediate neighbors once within blocks. Early
requested a click as soon as the marker was detected. Idle added a
250 ms delay before the request. These labels describe the schedule.
Actual age at mouse-up varies. In particular, launch work can still
submit another frame after the marker.

Medians in ms across all eight blocks. Up to send is measured from
application mouse-up return. Send to submit uses the first Rune
submission marker following the first post-settle build. The remaining
columns start at click posting. Capture is entry to the observer callback
for the first changed 85-point patch. Exact is the stream display label
at the start of the final sequence of exact green samples.

| Host | Schedule | Up to send | Send to submit | Post to send | Capture | Exact |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| GPUI trace | Early | −0.41 | – | 16.59 | 45.44 | 56.91 |
| GPUI trace | Idle | −0.33 | – | 22.53 | 68.85 | 66.43 |
| Rune trace | Early | 12.24 | 0.46 | 34.29 | 50.39 | 495.38 |
| Rune trace | Idle | 1.41 | 0.47 | 19.93 | 40.15 | 476.79 |
| Rune skip | Early | 14.12 | 0.49 | 65.08 | 78.20 | 554.29* |
| Rune skip | Idle | 1.62 | 0.56 | 13.07 | 32.76 | 473.40 |
| Rune once | Early | 1.73 | 0.44 | 39.26 | 59.34 | 488.07 |
| Rune once | Idle | 1.11 | 0.71 | 15.28 | 32.13 | 464.56 |

\* Seven exact observations. Rune skip early in block 7 ended at
RGB (12, 255, 8). Its first response and all other observed timings
remain included. The earlier [first-click](first-click.md) study
separates the long Rune color transition from first response.

Subtract each pair within the same block before taking a median.

- Rune trace early minus idle took **10.18 ms longer from up return
  to send** and 14.05 ms longer from post to changed capture.
  Send to submit differed by −0.045 ms. The early wait occurred
  mainly before the message.
- Rune once early minus trace early was −11.39 ms from up return to
  send (six of eight faster) and −0.82 ms from post to changed capture.
  At idle the corresponding differences were +0.004 and +0.42 ms.
- GPUI sent inside window mouse-up in all 16 main launches. The paired
  early minus idle change for up return to send was −0.07 ms. Its
  dispatch semantics differ from Rune. A negative value simply means
  dispatch happened before AppKit returned.

## Load and limits

The timed guest batch ran for 170.54 s on a shared 16-core host.
Other tracks paused heavy builds. The host still became busy. The
[load log](../scripts/explorer/raw/input-pacing/paired-load.jsonl)
and [half-run comparisons](../scripts/explorer/input-pacing/halves.csv)
retain the entire run. The split is a sensitivity check chosen after
seeing the load rise. No block was removed.

| Blocks | Host busy | One-minute load | Rune trace early minus idle, up to send | Same contrast, post to capture |
| --- | ---: | ---: | ---: | ---: |
| 0–3 | 51.9% | 6.66–8.48 | +10.18 ms | +6.84 ms |
| 4–7 | 66.6% | 8.48–127.54 | +10.37 ms | +58.03 ms |

Epoch boundaries around guest launches approximate the host counter
windows. All input timings use only guest clocks. The two halves
differ in ordering, ages and other work, so this does not isolate the
effect of host load. The earlier half is the closer approximation to a
quiet repeat. The late launch tails cannot be assigned to the renderer.

The CoreVideo callbacks reported a nominal period of 16.67 ms. Rune
a8ca769, platform/display_link.rs, admits an immediate rested frame
when 1.5 periods have elapsed since submission and its previous target
has passed. We used the age threshold from the previous study. The
actual pacing decision also depends on the target, the timing of the
redraw and whether a usable tick is pending. No private Rust state was
read. The last observed start or stop is missing for three older
launches. No state was imputed.

A direct guest wall-clock comparison gives submission age at up entry.
For shell send, the original pre-posting calibration had a worst bracket
of 3.176 ms and a maximum discrepancy of 1.579 ms at receipt, both in
block 3 Rune trace idle. Recomputing dispatch with the local application
up bracket (at most 1 µs wide) preserved all tick orderings. For the
seven recent trace and skip clicks, dispatch shifted by at most 0.5 µs.

The new evidence includes variation absent from the prior run. Six
early Rune mouse-downs had three main-loop wakes instead of two.
One block 5 Rune trace lacked a recorded post-up before-waiting span
within the hook's 140 ms window. Replay records counts and missing
boundaries. Ordering checks are post-collection regression assertions
on all launches. No dispatch or color observation was substituted.

The first post-settle submission is a software marker. This probe did
not identify a drawable in the capture as [frame-submit](frame-submit.md)
did. Observer callback and display label are separate times and can
occur in either order. Neither proves physical presentation.

## Recommendation and replay

Keep submission pacing enabled. For a scoped upstream experiment, test
draining queued input before waiting for a display tick when a stopped
link restarts with a recent submission. Keep the presentation cap,
event order and drag handling intact. Measure send and first changed
capture separately. The forced error is a diagnostic only. No production
or dependency edits were made.

The [field guide](../scripts/explorer/raw/input-pacing/notes.txt)
includes guest commands, provenance and names of all failed or missing
observations. Replay from the checkout or extracted evidence kit with
the prior input-route and frame-delivery scripts available.

```sh
s=scripts/explorer/input-pacing
python3 -IB "$s/report.py"
python3 -IB "$s/report.py" --routes
python3 -IB "$s/report.py" --age
python3 -IB "$s/report.py" --halves
python3 -IB "$s/report.py" --load
python3 -IB "$s/test_report.py" -v
```

The default CSV and campaign() use microseconds. groups() yields each
condition and its per-block metric dictionaries, then signed contrasts.
Only exact and its corresponding paired differences have a missing
value. The pilot is block −1 in routes.csv and is separate from every
summary.
