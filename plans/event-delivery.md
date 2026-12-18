# Where the first click waited in AppKit

16 December 2026 · [Guest records](../scripts/explorer/raw/event-delivery/) ·
[Matched distributions](../scripts/explorer/event-delivery/summary.csv) ·
[Replay](../scripts/explorer/event-delivery/report.py)

**Most of the longest Rune click elapsed before the first observed AppKit
mouse-down.** In block 5 the patch first changed 1,001.47 ms after posting.
Of that, 871.52 ms had already elapsed when the app entered
`NSApplication.sendEvent:`. The uninstrumented Rune process in that same
block also had a long wait, 758.96 ms to shell dispatch and 933.57 ms to
first change. The host was under extreme load. The hook locates a delay
in these launches. It cannot assign the delay to the OS, guest scheduling
or a particular renderer task, or retrospectively locate the
[previous study's](startup-dispatch.md) 1,040 ms dispatch.

## Which interval dominated?

The following intervals are contiguous within each trial. The first two
event boundaries are entry to the application method for left down and
left up. The shell stamp marks dispatch of the Luau message. The last
boundary is the first changed patch in the guest capture.

| Longest immediate trial per renderer | Post to down | Down to up | Up to shell | Shell to first change | Total |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rune, block 5 | 871.52 | 2.76 | 54.24 | 72.96 | 1,001.47 |
| GPUI, repeated block 1 | 99.33 | 41.63 | 0.11 | 1,166.32 | 1,307.39 |

Times are milliseconds, rounded independently. The GPUI outlier took
1.85 ms from shell dispatch to settle. A GPUI build finished 143.32 ms
after posting. The remaining delay includes work after that build and
capture uncertainty. The trace has no frame identifier tying a build to
a displayed pixel.

Across 12 measured clicks on each renderer, **GPUI sent the shell
message during mouse-up handling** (0.39–1.99 ms before the application
method returned). **Rune sent after the return** (0.70–54.17 ms later).
This distinction persisted in all four instrumented conditions. It
accounts for a small part of Rune's slowest click. Shell settle took at
most 0.51 ms on Rune. Do not attribute time before the send to Luau
message evaluation.

## Paired observations and controls

Six launches per row. Each entry is a median in ms. Component medians
need not add to the median total. Controls used the same observer and
tracing with the application hook omitted. A dash indicates an
unobserved boundary.

| Build and input timing | Post to down | Down to up | Up to shell | Post to shell | Shell to first | Post to first | Post to final green |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Rune immediate | 119.48 | 2.68 | 7.56 | 133.08 | 52.85 | 178.49 | 686.83 |
| Rune delayed | 20.64 | 0.98 | 1.64 | 24.00 | 75.81 | 95.01 | 503.34 |
| Rune control, immediate | – | – | – | 98.76 | 52.61 | 146.71 | 621.72 |
| GPUI immediate | 74.40 | 2.06 | 0.05 | 99.78 | 55.47 | 183.40 | 183.40 |
| GPUI delayed | 36.16 | 3.09 | 0.07 | 49.14 | 64.59 | 99.60 | 99.60 |
| GPUI control, immediate | – | – | – | 36.00 | 36.10 | 90.15 | 90.15 |

* In all six immediate pairs Rune took longer than GPUI to reach
  application mouse-down (median paired difference +66.63 ms). In
  delayed pairs this split three each way (+2.82 ms). Calculate each
  difference within a block before taking the median.
* Waiting one second reduced Rune's post-to-down time in five pairs
  (median −82.03 ms) and post-to-first time in four (−58.13 ms).
  The previous study split four each way on first change. There is no
  basis here for a fixed delay in the app.
* Immediate instrumented runs took longer to show a first change than
  controls in four Rune pairs (+61.00 ms) and five GPUI pairs (+93.47 ms).
  Probe effects and rapidly changing load are confounded. Never subtract
  these differences as a fixed cost or use this run to rank renderers.

## Evidence quality

The [driver](../scripts/explorer/event-delivery/delivery.py) ran two pilots
and six blocks of six fresh processes. Within blocks a balanced Latin
square puts each condition in each position once and each ordered
neighbour pair together once over the series. The initial GPUI immediate
trace in block 1 placed the first green frame 2.935 ms before application
mouse-down and 4.689 ms before shell send. The existing startup check
rejected it. The clock brackets alone cannot account for that reversal.
The original six records remain in [batch A](../scripts/explorer/raw/event-delivery/blocks-a.jsonl).
The primary analysis uses a [complete repeat](../scripts/explorer/raw/event-delivery/repeat-1.jsonl)
at the end, in the original order, retaining the 1,307 ms GPUI outlier.
Omitting block 1 entirely leaves Rune's immediate post-to-down interval
longer in five of five pairs (+98.20 ms). Its delayed first change is
faster in four of five (−85.54 ms).

Concurrent builds drove the host's one-minute load average above 500.
The [run log](../scripts/explorer/raw/event-delivery/notes.txt) records
the guest control outage, command timeout and verified recovery. Six
blocks cannot support stable tail estimates. Immediate means no added
sleep. For example, the slowest instrumented Rune click was posted
1,312 ms after the marker even without sleeping. The deliberate extra
wait is after marker delivery and a resident memory read. Posting still
requires a foreground and hit-window ownership check.

The [probe](../scripts/explorer/event-delivery/Receipt.m) instruments
only the disposable app process. It timestamps the original application
and window implementations of `sendEvent:` after checking event type,
then records their returns. It writes four records after mouse-up has
returned. It checks neither kernel ingress nor earlier event-loop work.
The post-to-down interval includes CGEvent posting, delivery, possible
queueing and any processing before the observed method. A slow interval
could reflect a busy recipient. To narrow it further, timestamp event
dequeue and the renderer input callback on a quieter guest.

Posting, event receipts and Python anchors use CACurrentMediaTime.
The [existing shell conversion](../scripts/explorer/first-click/report.py)
uses a wall reading between two monotonic timestamps just before asking
the observer to click. Across accepted trials maximum anchor width was
176 µs and offset drift 80 µs. The in-process receipt brackets were at
most 1 µs wide. Their wall offsets differed from the request estimate
by at most 5 µs. These checks do not validate the virtual display clock.
The [same observer](first-click.md#what-the-observer-measures) uses
ScreenCaptureKit timestamps from complete guest samples, requires the
first broad change across all 85 sampled points and tracks the last
uninterrupted exact green. It cannot measure physical scanout or a
sustained refresh rate.

## Reproduce

Reuse [the launch-memory stage](launch-memory.md#replay-and-provenance)
in a new private directory in the authorized macOS guest. Add
`scripts/explorer/startup-dispatch/dispatch.py` and this study's
`Receipt.m` and `delivery.py`. The same release binaries use the
parallel catalogue and deferred demos with the same synthetic clickable
Luau column and toolbox. [Checksums](../scripts/explorer/raw/event-delivery/guest.sha256)
cover executables, driver inputs, generated trial code and raw outputs.
Each command ran through the Sheprd rail with timeout 270 and guest
commands bounded to 240 s. Use fresh paths. The final block was repeated
because of the invalid capture.

```sh
swiftc -O -D PIXEL -parse-as-library first.swift trace.swift -o pixel
clang -Wall -Wextra -Werror -O2 -dynamiclib -framework AppKit -framework QuartzCore Receipt.m -o Receipt.dylib
python3 -B delivery.py -1 > pilot.jsonl
python3 -B delivery.py 0 1 2 > blocks-a.jsonl
python3 -B delivery.py 3 4 5 > blocks-b.jsonl
shasum -a 256 gpui gpui-parallel rune rune-parallel app/main.luau run.py run_native.py measure.py first.swift trace.swift pixel dispatch.py Receipt.m delivery.py delivery_trial.py Receipt.dylib pilot.jsonl blocks-a.jsonl blocks-b.jsonl > guest.sha256
python3 -B delivery.py 1 > repeat-1.jsonl
shasum -a 256 repeat-1.jsonl >> guest.sha256
shasum -a 256 -c guest.sha256
```

Replay offline in the checkout. The CSV uses microseconds. Blank trial
cells mark unobserved boundaries. A negative up-return-to-dispatch
interval means the message was sent before the return.

```sh
s=scripts/explorer/event-delivery
python3 -IB "$s/report.py"
python3 -IB "$s/report.py" --trials
python3 -IB "$s/report.py" --without-repeat
python3 -B "$s/test_report.py" -v
```
