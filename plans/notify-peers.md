# Two live Rune windows with motion disabled

The [poll change](notify.md) preserved delivery in two balanced pairs on the
dedicated macOS guest. In all eight revised main-to-peer sends, the workspace
trace recorded one target with `wake_main=false`. Both windows submitted
the new color every time. The main window made exactly one fewer submission
per such send than its matched original. There was no observed regression
requiring a shipping change.

[Per-click counts](../scripts/explorer/notify-peers/events.csv) ·
[Per-launch counts](../scripts/explorer/notify-peers/trials.csv) ·
[Receipts](../scripts/explorer/raw/notify-peers/first.jsonl) ·
[Hashes](../scripts/explorer/raw/notify-peers/SHA256SUMS)

## What ran

Two fresh launches of each build ran in before/after, after/before order
on VirtualMac2,1, macOS 27.2 build 26B123, four virtual CPUs and 8 GiB.
Each launch had a 660-point Luau shell and a 420-point inbox in **one PID**.
The shell opened the inbox via `app:window`. The driver arranged them
side by side, raised each through guest accessibility and sent a total of
12 tagged clicks per launch. After the inbox closed itself the shell reopened
it and sent one more update. Its window number was reused. This tests
hide/show and continued delivery, without establishing destruction or
recreation of the underlying window.

Every click had one down and one up in the intended key NSWindow. The
Swift driver checked the foreground application and PID-filtered window
list before posting. The AppKit observer captured the tag, window number
and key flag on receipt. Both windows were still on screen and separated
at both boundaries of every send and provider interval. The peer started
partially overlapping the main window on first open, before arrangement.

Both modules run the [same Luau](../scripts/explorer/notify-peers/window.luau)
with opposite destinations and independent counters. The sender increments
and sends the new value to the other module. Both views select a color from
the local counter plus a shared provider offset. In each direction one
separate request went to a Python process provider. All eight requests
across the four launches had the expected parent, origin and counter and
returned the right offset. The worker's requested 65 ms sleep yielded
67.499–77.589 ms from stdin receipt through reply construction.
Both outputs changed after the reply was ready. Across 28 counter sends
and eight provider requests, replay observed 72 expected color transitions,
one on each window per change. All 12 host requests had the expected
visible-window set at the end of their intervals.

## Submission counts

Each row counts both windows in two runs per build. Each event interval
starts just before posting down, includes an intended 18 ms hold, and ends
at the recorded sample boundary after a 550 ms wait from posting up
(700 ms for open/close). Launch totals include setup, raising and gaps.
These windows of observation also include incidental input and focus work.

| Route | Clicks per build | Before | Revised |
| --- | ---: | ---: | ---: |
| Main sends, main output | 8 | 32 | 24 |
| Main sends, peer output | same 8 | 18 | 18 |
| Peer sends, both outputs | 6 | 40 | 40 |
| Main provider | 2 | 24 | 24 |
| Peer provider | 2 | 26 | 22 |
| Open, close, reopen | 6 | 34 | 33 |
| All click intervals | 24 | 174 | 161 |
| Whole launches | 24 | 224 | 211 |

Whole launches were 112 → 107 and 112 → 104. For main sends the per-block
counts were 25 → 21 both times. The other five fewer submissions across
launches came from one open and one peer provider interval. Both routes
kept broadcasting on the revised build. The counts vary and do not support
crediting that difference to the guard. The peer sends, providers and host
requests each logged at least one two-target broadcast on the revised build.
The original binary lacks the workspace notification trace. Its blank
wake columns mean unobserved. Each launch logged 27 successful five-node
view reads with the common reader probe.

The events table counts commits at least 250 ms after posting up through
the recorded event end in `late`. Three before and one revised submission
crossed that boundary, all on provider requests. The trials table uses
`late` for commits at least 500 ms after the final up post until stop,
including an extra 850 ms observation. All four counts were zero.
The shortest interval from last commit to stop was 1,332,807 µs.
This bounds the observed idle tail only. Callbacks without submissions
and energy use were outside the probe.

## Evidence boundaries

The [observer](../scripts/explorer/notify-peers/observe.m) enables drawable
readback and adds a one-pixel blit at three-eighths width and half height.
Replay joins acquire, present request, texture size, commit, completion,
direct present and presented callback by process-local acquisition number.
The 1320- and 840-pixel output widths distinguish windows in this fixed
2× layout. These are sampled pixels in completed Metal command buffers.
All 435 timed submissions had successful completion. Every reported
`presentedTime` was zero. The readback establishes output contents at one
point, without measuring compositor presentation or full-page correctness.
The extra blit, callbacks and tracing can change scheduling.

Guest Mach time uses 125/3 ns per tick. The view probe's adjacent Core
Animation samples agreed within 2 µs after conversion. Provider times
use Core Animation microseconds. Notification lines use stderr byte ranges
around each post and wait, without asserting a precise per-commit cause.
[Host load](../scripts/explorer/raw/notify-peers/first-load.jsonl) was sampled
separately, with 1-minute load 8.34–9.76 on 16 logical cores. This small
experiment tests delivery and counts with motion off. It cannot establish
latency gains, general idle behavior or the effect of enabled motion.

## Replay and repeat

From the repository or extracted measurement kit, run the following.
The tests reconstruct both tables from the captured JSONL, check the
manifests, separate the pilots, then challenge key receipt, delivery,
provider origin and target checks using altered copies of real records.

```sh
S=scripts/explorer/notify-peers
python3 -IB "$S/test_report.py" -v
python3 -IB "$S/report.py" --csv | cmp - "$S/trials.csv"
python3 -IB "$S/report.py" --events | cmp - "$S/events.csv"
(cd scripts/explorer/raw/notify-peers && shasum -a 256 -c SHA256SUMS)
```

The [payload manifest](../scripts/explorer/raw/notify-peers/payload.sha256)
pins the two unchanged Rune dev builds with optimized core from
[notify](notify.md), including the common reader probe. The prior slots
`gpui` and `rune` mean before and revised respectively. Both still use Rune.
Staging checked those hashes plus the original hook, style and restoration
source. [Deploy](../scripts/explorer/raw/notify-peers/deploy.log) records
tool versions and [the last transfer](../scripts/explorer/raw/notify-peers/delta3.log)
records the final compiled tool hashes. A successful 12-click pilot is
excluded. The three earlier pilots, their payload changes and
[diagnostics](../scripts/explorer/raw/notify-peers/diagnostics.txt) are
retained. The shell rejected a mod-only minimum size and an undersized
width. The final fixture passed without an AX size workaround.

To repeat the final experiment on the authorized guest, obtain the
original shipping directory with `before`, `after` and `window/hosts.tar`
as described in [notify](notify.md). Binaries stay outside the kit.
Use a fresh coordination directory and scratch subdirectory. Wait for
the coordinator's exclusive slot and `control.release` marker before start.
Run each command separately under the 270-second rail wrapper. Always
run finish after a successful claim, including on a failed trial.

```sh
S=scripts/explorer/notify-peers
W="$D/perf"
mkdir -p "$W"
python3 -IB "$S/stage.py" "$W/payload" "$SHIPPING"
(cd "$W/payload" && COPYFILE_DISABLE=1 tar -cf "$W/probes.tar" .)
python3 -IB "$S/machine.py" "$W" start
python3 -IB "$S/machine.py" "$W" deploy
python3 -B scripts/explorer/frame-delivery/load.py "$W/pilot-load.jsonl" python3 -IB "$S/machine.py" "$W" pilot
python3 -B scripts/explorer/frame-delivery/load.py "$W/first-load.jsonl" python3 -IB "$S/machine.py" "$W" first
python3 -IB "$S/machine.py" "$W" finish
```

The guest ran `--no-user` against the synthetic app. The
[finish log](../scripts/explorer/raw/notify-peers/finish.log) confirms
session restoration, final hash checks, suspension and release. The
private staging directory was removed before suspension.
