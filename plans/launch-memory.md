# Visible startup and peak RSS with the parallel catalogue

16 December 2026 · [Guest captures](../scripts/explorer/raw/launch-memory/) ·
[Summary](../scripts/explorer/launch-memory/summary.csv) ·
[Driver](../scripts/explorer/launch-memory/run.py)

## Results

Across 40 launches, the first marker appeared earlier in 7 of 8 GPUI
pairs and all 8 Rune pairs against the original serial defaults.
Median paired savings were **347 ms for GPUI and 546 ms for Rune**.
The catalogue stage alone shortened by 247 and 250 ms respectively,
in every pair. Time from launch to the first changed click patch improved
in 6 of 8 pairs for each renderer (median savings 351 and 481 ms).
That interval includes capture delivery and the delay before posting input.

Medians per build, eight launches each. Times are milliseconds. Click
columns start at event posting. The sampled peak ends at the first
marker, while the kernel peak includes the response and settling period.

| Build | Launch to marker | Click to change | Click to exact green | Launch to change | Sampled peak MiB | Kernel peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| GPUI serial | 1067 | 67 | 67 | 1350 | 152.5 | 153.5 |
| GPUI parallel | 795 | 67 | 67 | 1015 | 156.4 | 157.4 |
| Rune serial eager | 1330 | 76 | 535 | 1605 | 379.2 | 410.0 |
| Rune serial deferred | 1105 | 91 | 531 | 1364 | 113.1 | 143.9 |
| Rune parallel deferred | 787 | 130 | 561 | 1135 | 117.7 | 148.3 |

**Deferring demos explains the large Rune RSS saving.** Toggling only
that switch on the serial executable cut peak RSS in all eight pairs
(median 266.0 MiB). The combined Rune build saved 261.7 MiB against
eager serial. With demos deferred on both sides, peak RSS rose in
every pair by a median 4.2 MiB for GPUI and 4.5 MiB for Rune.

**Immediate Rune input needs another look.** Time from posting to first
change rose in 6 of 8 pairs against eager serial (median +67.5 ms,
range −77 to +236 ms). The median paired delay to action dispatch
alone rose 61.6 ms. Against deferred serial the increases were 33.1
and 37.1 ms respectively. GPUI's median paired change was +1.0 ms.
These trials cannot isolate the cause. Repeat with a fixed delay after
the marker and a quiet host to distinguish startup contention from a
persistent input regression.

## Scope and limits

The [startup study](startup-phases.md) supplied both serial release
executables. The same Rune executable runs once with eager demos and
once with MF_DEFER_DEMOS=1. GPUI already deferred demos. Both combined
builds use the [parallel catalogue](catalogue-cost.md) and ordinary
windows defer demos. The fixture is the [same clickable Luau column](../scripts/explorer/startup-phases/click.luau)
with the same 248-component toolbox, no user folder or providers.
Each new process reads an already hashed executable. File caches can
be warm. Eight blocks alternate old and new order. The serial Rune
deferred arm lies between eager and combined. Each host leads four times.
Subtract within block, then take the median. Five pilots stay separate.

Launch starts before process creation. The first sampled marker and
first changed patch use guest ScreenCaptureKit display timestamps.
Immediately after receiving the marker and taking a resident memory
sample, the observer checks foreground ownership and posts one real
click inside the VM. Use the [first-click definitions](first-click.md#what-the-observer-measures)
for the 85-point change, green threshold and lasting exact green.
The last sample is at least 650 ms past threshold. These are guest
observations. No physical scanout or sustained refresh-rate claim follows.

**Peak RSS** is the macOS wait4 ru_maxrss counter in bytes for the app
PID through SIGTERM after the click trace, including the animation.
The driver also reads proc_pid_rusage on a nominal 10 ms wait until
marker callback, at that callback and after observation. Sampled launch
peak takes only reads completed by the marker's display timestamp and
can miss short spikes. Footprint is separately recorded. Neither metric
is system-wide or a sum with the capture process. Scheduling, sampling,
tracing, concurrent builds and the virtual display can affect timing.
Eight paired observations give little tail precision.

## Replay and provenance

The [overlay](../scripts/explorer/raw/launch-memory/combined.patch)
reconstructs six staged files on 3315d225acc01bd54e473a727c09ab4a18b77316.
Snapshot at 14:19:31 Pacific before the concurrent matches_snapshot change.
It includes catalogue and compiled chunk changes, Rune window deferral,
Rune explicit transition handling and GPUI button dimensions. The last
two features have no explicit request in this fixture. The combined
timings cover the whole build. Only the serial Rune deferral comparison
uses identical binaries. Reuse the startup stamps except for their private
Rune switch. Source hashes precede instrumentation. Host and guest manifests
identify the executables and observer. Apple Silicon macOS 27.0.1, Rust
1.100.1, release thin LTO. Guest VirtualMac2,1 macOS 27.2 (26B123),
4 vCPU, 8 GiB, 16 KiB pages, single 1280 × 720 point display at 2×.

Use fresh paths with the pinned target/phase16 from the earlier
[startup reproduction](startup-phases.md#reproduce). The commands below
omit the Sheprd rail and timeout 270 wrappers. Stage the earlier observer
only when target/click16 is absent. Transfer target/memory16 into a fresh
private guest directory with existing capture and input permissions.

```sh
s=scripts/explorer/launch-memory
bash "$s/build.sh" stage
bash "$s/build.sh" rune
bash "$s/build.sh" gpui
bash scripts/explorer/first-click/stage.sh
bash "$s/stage.sh"
```

Run these only in the dedicated guest.

```sh
swiftc -O -D PIXEL -parse-as-library first.swift trace.swift -o pixel
shasum -a 256 gpui gpui-parallel rune rune-parallel app/main.luau run.py run_native.py measure.py first.swift trace.swift pixel > guest.sha256
python3 -B run.py -1 > pilot.jsonl
python3 -B run.py 0 1 2 3 4 5 6 7 > launch.jsonl
```

Offline replay reads only the archived inputs.

```sh
python3 -B scripts/explorer/launch-memory/report.py
python3 -B scripts/explorer/launch-memory/test_report.py -v
```

See [run notes](../scripts/explorer/raw/launch-memory/notes.txt)
for retries and sampling details. Summary times are µs, memory in bytes
and sample counts unitless. The final column counts negative values.
