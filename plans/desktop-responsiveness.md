# Does the Inbox keep responding while its provider is blocked?

16 December 2026. Release builds from `6df26c2127d72d7da4b499fc355c5e88f9e577b4`.
[Guest samples](../scripts/explorer/raw/desktop/) ·
[Probe](../scripts/explorer/desktop/run.py) ·
[Offline report](../scripts/explorer/desktop/desktop_report.py)

**Both hosts changed the row before the blocked provider was released on
every trial.** The request remained outstanding for 7.69–7.84 s on GPUI
and 9.12–9.38 s on Rune. All 16 blocked processes acknowledged completion
after release. All 16 controls acknowledged before idle. All 288 clicks
met the broad directional test by the first changed sample
(at least 43 of 85 points moved four levels). The slow Rune tail deserves
a repeat with more launches.

## Warm mouse post to observed guest color, ms

| Release arm | First median | First p95 | First p99/max | Near median | Near p95 | Near p99/max |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| GPUI quiet, done | 42.283 | 53.203 | 53.496 | 42.283 | 53.203 | 53.496 |
| GPUI active, done | 40.859 | 54.882 | 55.434 | 40.859 | 54.882 | 55.434 |
| GPUI quiet, blocked | 39.980 | 53.368 | 54.319 | 39.980 | 53.368 | 54.319 |
| GPUI active, blocked | 41.121 | 53.058 | 53.772 | 41.121 | 53.058 | 53.772 |
| Rune quiet, done | 27.427 | 38.822 | 38.933 | 346.634 | 372.782 | 388.034 |
| Rune active, done | 31.370 | 39.811 | 39.975 | 347.665 | 370.464 | 373.332 |
| Rune quiet, blocked | 33.501 | 39.635 | 39.689 | 350.818 | 373.051 | 374.366 |
| Rune active, blocked | 31.923 | 43.125 | 67.869 | 352.991 | 373.945 | 379.639 |

With queries active, the median paired effect of blocking on first change
was **−0.1045 ms GPUI, +1.7665 ms Rune**. The individual differences
ranged from −14.527 to +14.208 and −16.660 to +28.058 ms respectively.
With the provider blocked, active minus quiet was +1.0375 ms and +0.102 ms.
The signs varied. This demonstrates progress during a stall, with too few
independent launches to rule out a tail penalty. See the [full distributions](../scripts/explorer/desktop/summary.csv)
for initial clicks and paired changes. `traffic` means active minus quiet
and `stall` means blocked minus done.

The first query/explain pair finished before the first color timestamp
on all 144 active clicks. Of 432 pairs, 427 agreed on selection and five
returned stale. GPUI had one stale with the provider blocked. Rune had
two blocked and two done. In [block 2](../scripts/explorer/raw/desktop/block2.jsonl),
Rune active blocked click 8, the third pair returned stale 38.319 ms
after posting, before the slowest warm first change at 67.869 ms. The
trace cannot assign causality. Active blocked query/explain median / p95
was 0.6075 / 1.908 ms on GPUI and 0.7765 / 2.752 ms on Rune including
transport, stale results and first clicks.

## Idle, startup and keyboard

Before picking, the blocked launches later assigned active traffic showed
8–13 complete window samples on GPUI and 9–12 on Rune in one second.
Interrupt wake counts were 14–16 and 12–13 respectively. The streams
cannot prove an idle renderer was drawing. The CSV gives per-launch
counter distributions. `cpu_raw` retains the sum of the two rusage deltas
without converting their units, despite the driver's `_ns` field names.
Counts also include stale replies and first pairs completed before first
color per nine-click launch. Durations are in milliseconds.

[Minimal process starts](../scripts/explorer/raw/desktop/extras.jsonl)
took a median **430.7485 ms GPUI and 532.611 ms Rune** to the first guest
marker. Even the minima (407.667 and 474.435 ms) missed 100 ms here.
Keep the list launches separate, including the 2,367.596 ms GPUI and
1,144.133 ms Rune outliers. Blocking happened after process creation.
Launch differences cannot be attributed to a later decision to release.

The [native probe](../scripts/explorer/desktop/native.swift) found an AX
focused element on both hosts. With no mouse focus click, PID-directed
A, Option-E and E events on the guest US layout yielded exactly the
[Luau fixture's](../scripts/explorer/desktop/native.luau) ASCII and accent
signals on both (field values `a`, then `aé`). That checks initial focus
and dead-key composition. A full IME candidate session, marked text and
focus across reload remain untested. Neither accessibility tree exposed
a button matching “Blocked sample” by title or description within the
search depth. No AXPress was attempted. Disabled OS actions remain open.

## What was paired

The same 10,000-row [Luau list](../scripts/explorer/presentation/inbox.luau)
ran on both hosts. The [staging script](../scripts/explorer/desktop/stage.sh)
adds the second-row Inspect command and subscribes the Inbox to a real
process provider. The [worker](../scripts/explorer/desktop/worker.py)
announces readiness. Luau sends work. The worker records its PID and waits
for the driver to open a FIFO before publishing completion. Luau acknowledges
that update back to the process. The driver checks liveness and absence of
early acknowledgement, opens the gate and waits for the acknowledgement.
The control completes before idle. The blocked arm releases only after the
last color trace. This tests an outstanding request on a separate process in
the same workspace. It leaves the UI thread free by design. It does not
test a second window, an in-process lock, backlog or queue saturation.

Every launch grants read and inspection. After idle, use Inspect and pick
row 1, check a current capture and query it. Quiet sends nothing further.
Active runs three serial query and revision-guarded explain pairs after
each mouse post, waiting 10 ms between pairs. The [client](../scripts/explorer/presentation/first_pixel.py)
checks agreement on selected state unless stale. RGB is a separate check,
since style toggles alone can leave reported selection unchanged.
The comparison isolates added traffic after a pick. For arming alone see
[Journey 7](journey-7.md).

GPUI goes first in even blocks, Rune in odd. Each host starts with quiet
done, active done, active blocked, quiet blocked, rotating left by block
index. One fresh process per cell per block. Nine clicks each, with click
1 reported separately. Pair within a renderer by block and click index,
holding the other factor fixed. Positive differences mean longer under
traffic or blockage. The 32 warm clicks in a cell share four launches.
Medians average the central values. Nearest-rank p95 is rank 31 and p99
is **the maximum**. These tails describe this sample only.

## Clocks and limitations

* Use the [first-pixel method](first-pixel.md#what-counts-as-a-change).
  The Swift observer checks foreground and window ownership, posts a real
  mouse press and release inside the guest and samples 85 points. First
  means any change from the pre-post reference. Near means the start of
  the final uninterrupted sequence within 20 levels of the target on every
  channel, including the picked overlay. Sampling lasts at least 250 ms
  after the looser threshold. This is bounded convergence. It cannot prove
  animation ended. The guest ticker starts for picking, after idle.
  Display timestamps may lead callback delivery. Samples can skip frames.
  Neither latency measures physical scanout or per-frame CPU work. The
  8.33 ms rendering budget and sustained 120 Hz remain unverified.
* Raw clock values use guest monotonic microseconds. Each trace records
  post, the reference and subsequent frame rows as in the earlier study,
  plus request triples of start, explain send and end with a stale flag.
  Gate times are driver observations. The acknowledgement includes polling
  at 10 ms intervals. It confirms recovery, with limited timing resolution.
* The [idle observer](../scripts/explorer/desktop/access.swift) takes a
  second ScreenCaptureKit stream of the largest measured app window at
  64 × 64. After 500 ms it signals readiness. Count [complete samples](https://developer.apple.com/documentation/screencapturekit/scframestatus/complete)
  by callback time inside a nominal one-second no-input interval before
  picking. A sample can include window effects or startup work. The window
  stream and display capture can both perturb scheduling. No matching app
  render counter is available here. Darwin process interrupt and package
  wake counters and user plus system CPU time exclude the separate worker.
* Minimal launch uses a single solid magenta Luau column, no Inbox mod
  or process provider. Six fresh process pairs alternate host order after
  the list runs. Start is just before process creation and end is the first
  marker display timestamp. The observer was already running. The same
  example binary and toolbox remain. Process state is fresh, OS and file
  caches warm. This does not time boot-cold launch or prove input readiness.

## Reproduce

Build host macOS 27.0.1 (26A434), arm64 Rust 1.100.1 (20ddd0171),
Cargo 1.100.1 (3acc79c0c), locked release profile, thin LTO, 16 codegen
units. Guest VirtualMac2,1 on M4 Max, four virtual CPUs, 8 GiB, macOS
27.2 (26B123), Swift 6.4.2, Python 3.9.6, single 1280 × 720 point
display at 2×. Shared machine with concurrent development and builds.
The release source was extracted separately while this checkout changed.
The initial working-tree GPUI pilot and interrupted builds are excluded.
Some Cargo calls were stopped before the time limit to separate queued
work and final linkage. Both pinned commands completed.

From the checkout containing the probe, use fresh paths under target.
The two builds share one output name. Copy each immediately.

```sh
set -eu
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
mkdir -p target/desktop-src target/desktop16
git archive 6df26c21 | tar -xf - -C target/desktop-src
cp -R scripts/explorer/desktop target/desktop-src/scripts/explorer/
cargo build --manifest-path target/desktop-src/Cargo.toml --target-dir "$PWD/target" \
  --locked --release -p moonframe-app --no-default-features --features gpui,messaging --example window_agent
cp target/release/examples/window_agent target/desktop16/gpui
cargo rustc --manifest-path target/desktop-src/Cargo.toml --target-dir "$PWD/target" \
  --locked --release -p moonframe-app --no-default-features --features rune --example window_agent \
  -- -C linker="$PWD/scripts/explorer/presentation/clang"
cp target/release/examples/window_agent target/desktop16/rune
(cd target/desktop-src && bash scripts/explorer/desktop/stage.sh ../desktop16)
```

Transfer only the stage to a reserved, already authorized VirtualMac.
**The following commands post real input. Guest only.** Use a private
empty working folder, no competing input or inherited Moonframe settings.
Keep stderr and stop on error. Run each block separately.

```sh
set -eC
swiftc -O -parse-as-library -D PIXEL -D PICK marker.swift trace.swift -o pick
swiftc -O -parse-as-library access.swift -o access
swiftc -O native.swift -o native
shasum -a 256 gpui rune app/mods/inbox/main.luau app/main.luau app/providers/gate/worker.py
./gpui --no-user --check
./rune --no-user --check
python3 -B run.py 0 --pilot --clicks 2 > pilot.jsonl
python3 -B run.py 0 > block0.jsonl
python3 -B run.py 1 > block1.jsonl
python3 -B run.py 2 > block2.jsonl
python3 -B run.py 3 > block3.jsonl
python3 -B extras.py > extras.jsonl
```

Copy the recordings back with hash verification, then clean up guest
staging and release the reservation. Retain each new campaign separately.
Replay this one offline from the repository root.

```sh
python3 -B scripts/explorer/desktop/desktop_report.py
python3 -B -m unittest discover -s scripts/explorer/desktop -v
```

[Staged hashes](../scripts/explorer/raw/desktop/builds.sha256) cover both
executables, fixture and probe sources, including preparation-only files.
Cargo.lock SHA-256 was
`bd1fdcffc7d4c3a10ef859a1493429258b5d12dbf6e9f6a04b05236eff2c84f6`.
The [two-click pilot](../scripts/explorer/raw/desktop/pilot.jsonl) used
the pinned hosts with active traffic and a blocked worker. Keep it outside
the four-block comparison. During calibration the first window observer
aborted before capture because Core Graphics was uninitialized. Starting
AppKit with activation prohibited fixed it. An early keyboard calibration
left Inbox loaded alongside the input fixture, and the provider failed
before reporting text. The separate native pass removes the Inbox mod.
The guest channel briefly returned OS error 35 during preparation.
Every Rune list launch logged "another Rune app owns the native menu".

The [benchmark archive](renderer-benchmarks.md#10-what-happens-when-a-provider-stalls)
rebuilds the `desktop-provider` distributions from the guest traces.
See the [second-window study](desktop-peer.md) for a provider running
in a different window of the same process.
