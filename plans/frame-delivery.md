# Click to captured frame in the quiet guest

16 December 2026 · [Per-click buffers](../scripts/explorer/frame-delivery/buffers.csv) ·
[Distributions](../scripts/explorer/frame-delivery/summary.csv) ·
[Raw records](../scripts/explorer/raw/frame-delivery/) ·
[Replay](../scripts/explorer/frame-delivery/report.py)

**The one-second Rune tail did not recur.** Across 12 fresh Rune processes,
the first changed patch carried a guest display timestamp 41.30–60.91 ms
after posting. GPUI ranged from 37.82 to 48.78 ms. The slowest
[earlier Rune click](event-delivery.md) spent 871.52 ms before AppKit
mouse-down. This time the longest such interval in the six instrumented
Rune runs was 11.58 ms.

**The display timestamp can be ahead of the observer.** In all 24 main
launches the observer entered the callback for the first changed buffer
**11.904–13.840 ms before** its ScreenCaptureKit display timestamp.
Reading the buffer and comparing the patch took a further 0.031–0.350 ms.
Treat the display timestamp as a stream label. It cannot establish the
instant of physical presentation. The callback entry and completed color
read provide separate observations of when the change reached the probe.

## Paired results

Medians in ms from just before posting mouse-down. Each row has six
launches. Controls omit the AppKit hook and retain the observer and shell
trace. The final column uses the beginning of the last uninterrupted run
of exact green samples.

| Renderer | AppKit down | Shell send | Changed buffer callback | Color read complete | Display timestamp | Final green timestamp |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Rune | 9.94 | 17.23 | 41.09 | 41.34 | 53.79 | 491.43 |
| GPUI | 10.61 | 10.99 | 30.20 | 30.44 | 43.29 | 43.29 |
| Rune control | – | 17.60 | 33.48 | 33.74 | 46.23 | 485.95 |
| GPUI control | – | 10.45 | 30.61 | 30.82 | 42.96 | 42.96 |

Subtract GPUI from Rune **within each block**, then take the median.
AppKit down split three each way (−0.20 ms). The time between down and
up entries was longer on Rune in all six pairs (+3.32 ms), as was the
time from up entry to shell send (+3.64 ms). As in the earlier study,
GPUI sent during mouse-up handling. Rune sent 1.35–5.19 ms after its
return. Shell settle took at most 0.264 ms across both hosts.

Rune's changed callback came later in five instrumented pairs
(+13.26 ms). The paired display difference was +13.09 ms. Without the
hook these gaps were +4.88 and +5.45 ms. Adding the hook corresponded
to +7.56 ms for Rune and −0.39 ms for GPUI at the paired median display
timestamp. Probe effects, scheduling and the phase of the capture stream
can all matter. No single adjustment is justified.

The color path also varied. In eight Rune launches the first changed
patch was RGB (254, 27, 253), with 24–26 intermediate buffers before
lasting green. In four (instrumented blocks 4 and 5 and controls 2 and
3), the first observed change was already exact green. Those four logged
two Rune submissions before shell settle and three afterward. The other
eight logged 25–27 afterward. All 12 GPUI first changes were exact green.
This records what the stream captured. It does not prove how many
intermediate frames the app rendered.

## Linking the times

The [probe](../scripts/explorer/frame-delivery/frames.py) assigns a
sequence number on entry to each stream callback. The same complete
CMSampleBuffer supplies the display tick, presentation timestamp (PTS)
and image for the 85-point grid. The observer packs all three alongside
its clock reads before emitting the trace. The replay joins by process
and callback sequence, verifies the raw tick conversion and PTS, and
checks the first changed row against the [broad change gate](first-click.md#what-the-observer-measures).
Across all 1,105 retained main-run records, PTS and display time agree
after truncation to microseconds. Both labels come from one sample. There is no renderer drawable ID
or physical display measurement.

For example, in Rune block 0 the first changed buffer is callback 18
for PID 24932. After posting, its callback entered at 30.472 ms and
completed the color comparison at 30.710 ms. The same buffer had a
display timestamp at 43.805 ms. The preceding retained buffer still
showed magenta. In every trial, display labels for the last unchanged
and first changed buffers were 16.666–16.667 ms apart. This bounds the
resolution of the sampled labels and says little about sustained
rendering speed.

The [AppKit clock calibration](event-delivery.md#evidence-quality) was
unchanged. Callback and posting boundaries use CACurrentMediaTime.
The widest wall-clock bracket was 16 µs, the largest within-run offset
drift 7 µs and the maximum discrepancy between the in-process and request
offsets 1 µs. The observer's down-post call itself took 1.13–5.91 ms.
Posting both events is included in the end-to-end measurements.

## Controls and limits

The pinned [release builds](launch-memory.md#replay-and-provenance),
synthetic Luau column, toolbox, AppKit hook and tiny off-patch ticker
match the earlier guest study. This run adds stream metadata and callback
timing. No deliberate sleep followed marker detection. Actual marker
timestamp to post ranged from 33.71 to 60.38 ms. Two pilots remain
separate. The first four blocks use a balanced order, then a forward and
reverse block keep each pair in both orders three times. There were no
retries or exclusions.

Other agents deferred builds. The [host log](../scripts/explorer/raw/frame-delivery/quiet-load.jsonl)
brackets the 31.33 s guest command with 33 samples on 16 logical CPUs.
One-minute load ranged from 5.90 to 7.33. Total busy ticks were 36.1%
of aggregate CPU ticks, at most 49.1% over any sampled interval. A one-minute reading above 500 was recorded during the
earlier study's control outage. These runs did not
randomize or reproduce the earlier host load. The smaller delays cannot
be attributed solely to scheduling, and six pairs give little tail
precision. A next experiment could record dequeue and renderer input
entry under deliberately varied load, with drawable IDs tied to the
visible patch.

## Reproduction

Offline replay from the repository root needs only Python and the
archived study scripts. The first command checks the source and raw
hashes and replays the two pilots and all six blocks. All campaign
durations are µs. A negative display_to_callback value means the
callback entered before the stream's display timestamp.

```sh
s=scripts/explorer/frame-delivery
python3 -IB "$s/report.py"
python3 -IB "$s/report.py" --buffers
python3 -IB "$s/report.py" --load
python3 -B "$s/test_report.py" -v
```

For fresh captures, use a new destination and the original
target/memory16 binaries. Transfer the stage to a private directory of
the authorized macOS guest. See [run notes and field layout](../scripts/explorer/raw/frame-delivery/notes.txt)
and the [guest manifest](../scripts/explorer/raw/frame-delivery/guest.sha256).

```sh
python3 -B "$s/stage.py" target/frame-stage --binaries target/memory16
```

Inside the dedicated guest only, in that directory, build the unchanged
application hook and the augmented observer.

```sh
clang -Wall -Wextra -Werror -O2 -dynamiclib -framework AppKit -framework QuartzCore Receipt.m -o Receipt.dylib
shasum -a 256 gpui-parallel rune-parallel app/main.luau run.py run_native.py measure.py first.swift trace.swift dispatch.py Receipt.m delivery.py Receipt.dylib > base.sha256
python3 -B frames.py stage
swiftc -O -D PIXEL -parse-as-library observe.swift stamps.swift -o pixel
```

On the host set GUEST to the private guest path and OUT to an empty
host directory. These commands omit the original pilot printout and
move checksum collection outside the timed batch for clarity. Each host command ran with the Sheprd rail and timeout
270. The guest command timeout was 190 seconds.

```sh
S=/Applications/Sheprd.app/Contents/MacOS/sheprd
python3 -B "$s/load.py" "$OUT/pilot-load.jsonl" "$S" machine exec moonframe-cast --timeout 190 --cwd "$GUEST" -- /bin/bash -ec 'set -o noclobber; python3 -B frames.py -1 > pilot.jsonl'
python3 -B "$s/load.py" "$OUT/quiet-load.jsonl" "$S" machine exec moonframe-cast --timeout 190 --cwd "$GUEST" -- /bin/bash -ec 'set -o noclobber; python3 -B frames.py 0 1 2 3 4 5 > quiet.jsonl'
```

Finish in the guest and verify the copies again after transfer.

```sh
cat base.sha256 > guest.sha256
shasum -a 256 frames.py trial.py observe.swift stamps.swift pixel pilot.jsonl quiet.jsonl >> guest.sha256
shasum -a 256 -c guest.sha256
```
