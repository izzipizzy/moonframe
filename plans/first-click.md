# First visible click after launch

16 December 2026 · [Raw recordings](../scripts/explorer/raw/first-click/) ·
[Driver](../scripts/explorer/first-click/run.py) ·
[Summary in µs and counts](../scripts/explorer/first-click/summary.csv)

**Rune's color spring explains most of the wait for green.** On the
same executable, switching it off advanced the first changed sample by
a median **1.37 ms**, the earlier green threshold by **204.48 ms** and
lasting exact green by **434.70 ms**. First change varied in both
directions. The longer wait for green should not be treated as input
latency or time spent waiting for a GPU.

## Immediate first click

Ten fresh launches per arm. Each number is a median in milliseconds
from posting mouse down and up, except the maximum first-change column.
The observer asks for the click as soon as it receives the launch marker.
All 50 clicks reached the shell and changed all 85 sampled points together.

| Arm | Shell dispatch | First change | First max | Green threshold | Near green | Exact green |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| GPUI | 10.46 | 48.20 | 58.56 | 48.20 | 48.20 | 48.20 |
| Rune | 31.82 | 59.16 | 350.89 | 271.31 | 414.35 | 481.02 |
| Rune deferred | 21.30 | 55.13 | 150.50 | 256.32 | 419.00 | 485.67 |
| Control, default spring | 19.16 | 59.03 | 89.03 | 259.58 | 426.24 | 492.91 |
| Same control, spring off | 29.37 | 58.43 | 89.43 | 58.43 | 58.43 | 58.43 |

![Every first click from event post to sampled color](../scripts/explorer/first-click/timeline.svg)

Pair by block before taking the median. Deferred Rune minus GPUI was
+2.58 ms to first change (four faster, six slower) and +211.45 ms to
threshold. The two control arms isolate the spring. With motion off,
first change was earlier in seven pairs and later in three, ranging from
19.85 ms earlier to 14.23 ms later. Threshold and exact green were
earlier in nine pairs. In the exception, the default arm already
reached exact green on its first changed sample.

### What happened after the first submission

For deferred Rune the median interval from the next drawn submission
after shell settle to first change was **32.89 ms**, against **229.50 ms**
to the threshold. Baseline Rune gave 26.98 and 242.03 ms. In 23 of
the 30 default-motion Rune trials, the first new color was (254, 27, 253).
The other seven reached (0, 255, 0) immediately on the first observed
change. Those seven recorded just three drawn submissions from the
first post-update build through observation end. Their distribution
was two baseline, three deferred and two control. No trace records
the internal spring decision, so the reason those launches skipped
visible intermediate colors remains open.

The slowest baseline Rune trial, block 10, took **223.81 ms** to reach
the shell. The next drawn submission came at 225.04 ms, first change at
350.89 ms and threshold at 567.56 ms. The slowest deferred trial in that
block spent 113.75 ms before dispatch and first changed at 150.50 ms.
Disabling color motion cannot explain delays before dispatch. All
immediate shell updates settled within 0.66 ms of dispatch.

### Wait one second, still the first click

A [separate series](../scripts/explorer/raw/first-click/later.jsonl)
repeated the first five block orders in new processes, waiting one
second after the marker callback. All 15 default-motion Rune launches
showed intermediate colors. Median first change / threshold in ms was
69.76 / 69.76 on GPUI, 60.98 / 226.51 on Rune, 61.47 / 224.10 on
deferred Rune, 55.04 / 216.16 on the control and 50.66 / 50.66 with
the spring off. The paired spring-off effect was −4.39 ms on first
change, −166.80 ms on threshold and −413.13 ms on exact green. Waiting
did not remove the color transition. This follow-up ran later, so it
cannot isolate startup from changing machine load.

**Recommendation.** Keep separate first-response and convergence metrics.
For actions where the color itself is the entire acknowledgement,
consider instant feedback. The diagnostic switch changes every color
in a press transaction. A blanket renderer change would also affect
deliberate animations. The [follow-up regression](instant-feedback.md)
checks the author's existing per-element opt-out in a headless Rune window.
The guest builds here predate that fix. Profile event delivery and
scheduling separately for the slow dispatches.

## Pairing and limits

The [pilot](../scripts/explorer/raw/first-click/pilot.jsonl) is retained
separately. The [main series](../scripts/explorer/raw/first-click/now.jsonl)
uses [ten block orders](../scripts/explorer/first-click/blocks.py).
Each condition occupies every position twice. Rows in the figure use
one-based block order. The first five orders rotate through all positions,
then each order runs in reverse. Each block contains the two original
executables, the original Rune with demos deferred, and both deferred
control conditions. Only compare the last two for the switch effect.
Nearest-rank p95 equals the maximum with five or ten observations.
These samples do not establish a population tail.

One immediate reference callback carried a display timestamp 3.865 ms
after posting despite arriving before it. Every reference was exact
magenta. Each subsequent sample came after both timestamps. During
the immediate series clock brackets were at most 462 µs wide and
offset drift at most 221.5 µs. Color intervals use the monotonic
clock directly.

## What the observer measures

Use the [startup column](../scripts/explorer/startup-phases/click.luau)
with the same magenta background and a single real click. The Luau
update selects a green background. Each process gets exactly one
click, with no pick, inspector traffic, user state or project data.
The [startup study](startup-phases.md#first-useful-input-and-idle)
stopped at a green threshold. The new observer retains the preceding
frames and another 650 ms of display samples after that threshold.

The [observer](../scripts/explorer/first-click/stage.sh) starts from
the same immediate Swift source, adds the [RGB sampler](../scripts/explorer/presentation/trace.swift)
and records the initial marker as a fallback if there is no subsequent
display callback before posting. It checks the foreground PID and window
ownership before posting a guest CGEvent down and up. A nonactivating
4 × 4 panel outside the sampled area starts ticking at that point to keep
the virtual display compositing. Neither machine input nor capture ran
on the host desktop.

Each frame samples 85 points at four-point spacing on a 17 × 5 grid,
centered at the marker in the 1280 × 720 guest stream. Rows hold display
timestamp, red min/max, green min/max and blue min/max. The reference
is the last callback before the post. Following rows append counts for
any RGB change and for a change of four or more levels toward green in
any channel. Only complete ScreenCaptureKit frames qualify.

* First is the first observed RGB difference at any of the 85 points.
  Broad requires directional movement at 43 or more.
* Threshold repeats the earlier test across the grid, green at least
  200 and red and blue at most 90. Near begins the final uninterrupted
  sequence within 16 levels of the target in each channel.
* Exact begins the final uninterrupted sequence of (0, 255, 0) across
  all points through the end of recording. This is a bounded check.
  A skipped frame can hide a transition or its first visible sample.

Display timestamps and post use guest monotonic microseconds. The driver
records monotonic, epoch and monotonic readings at start, callback,
request and end. The midpoint offset at request maps app trace events
to the guest clock. A build or drawn Rune submission after shell settle
establishes ordering only. It carries no color tag. There is no GPUI
submission counter. The screen series measures guest display output.
Physical input and scanout, dropped frames and sustained 120 Hz remain
unmeasured.

## Reproduction

Use the original [pinned stage](startup-phases.md#reproduce) at
3315d225acc01bd54e473a727c09ab4a18b77316. The two base executables,
toolbox and click fixture came directly from target/phase16.
The disposable [control build](../scripts/explorer/first-click/control.sh)
adds the earlier [color motion patch](../scripts/explorer/presentation/color-motion.patch)
after the same startup instrumentation. Its two arms differ only in
MOONFRAME_INSTANT_LIST. The patch selects tx.color_motion(Spring::NONE)
for the press transaction when the variable is present. Both control
arms enable MF_DEFER_DEMOS. No renderer files in the checkout change.

Release on arm64 macOS 27.0.1 (26A434), Rust and Cargo 1.100.1, locked
offline with thin LTO. Reserved VirtualMac2,1 macOS 27.2 (26B123),
4 vCPU, 8 GiB, one 1280 × 720 point display at 2×. Other builds and VMs
could affect scheduling. An initial transfer timed out during linkage.
The retry used verified files. Commands below omit the enclosing Sheprd
rail and timeout 270 wrapper. Use fresh paths for all new outputs.

```sh
mkdir target/click16 target/click-src
git archive 3315d225 | tar -xf - -C target/click-src
bash scripts/explorer/first-click/control.sh
bash scripts/explorer/first-click/stage.sh
```

Copy the staged directory to a fresh private directory in the authorized
guest. Run only there, with pre-existing event and capture permissions.
Run each series separately in that directory.

```sh
swiftc -O -D PIXEL -parse-as-library first.swift trace.swift -o pixel
shasum -a 256 gpui rune rune-control app/main.luau blocks.py measure.py run_native.py run.py first.swift trace.swift pixel > guest.sha256
python3 -B run.py gpui rune defer control instant > pilot.jsonl
python3 -B run.py $(python3 -B blocks.py 0 9) > now.jsonl
python3 -B run.py --delay 1000 $(python3 -B blocks.py 0 4) > later.jsonl
```

For offline replay from the checkout use the archived recordings.

```sh
cd scripts/explorer/first-click
python3 -B report.py
python3 -B timeline.py
python3 -B test_replay.py -v
```
