# When the second Rune inbox rebuilds

At 32ffc78a, a winning provider update ran one Luau view but rebuilt
**both native inboxes**. With neither owner changed, explicit invalidation
did the same native work. The [earlier clean step](frame-work.md) caught
a finite animation. All 32 runs reached Rune's host idle decision after
another 22 steps at 60 Hz (367 ms of simulated time).

[Six cases per run](../scripts/explorer/rune-idle/raw.csv) ·
[Every continuation after clean](../scripts/explorer/rune-idle/motion.csv)

## Where the view time went

The [two-inbox test](../crates/moonframe-rune/src/tests/inbox.rs) uses
two offline 100,000-row providers, independent scroll offsets, selections
and right-hand search focus. Right prepends two, left prepends one.
The stale left result loses. Neither owner uses checked row reuse.
The [patch](../scripts/explorer/rune-idle/inbox.patch) times each mount's
root `self.node` call and, inside that interval, conversion of the list's
row slice to native elements. Row timing excludes applying each root's
height and assembling the scroll container. Each side visited 472 typed
nodes and built 39 rows once per commit in all three cases. Node visits
count calls to `node`, including wrappers. They do not count Rune elements
or visible rows.

Median / nearest-rank p95 wall ms. Row share is the median of each
sample's combined row time divided by its native view time.

| Step | Runtime frame | Native view | Left mount | Right mount | Row share |
| --- | ---: | ---: | ---: | ---: | ---: |
| Right changes | 2.7067 / 2.9855 | 0.7732 / 0.8708 | 0.3828 / 0.4433 | 0.3686 / 0.4072 | 95.4% |
| Left changes | 2.6630 / 2.9639 | 0.7595 / 0.8577 | 0.3772 / 0.4160 | 0.3674 / 0.4236 | 95.7% |
| Invalidate | 1.1408 / 1.2564 | 0.7363 / 0.8175 | 0.3648 / 0.4066 | 0.3588 / 0.3898 | 96.2% |

The unchanged sibling's row conversion alone took a median 0.3730 ms
on the left and 0.3592 ms on the right. Those are measured costs.
A cache would still pay for validation, bookkeeping and any misses.
Skipping a mount wholesale would also skip the list's `drawn` marker
and scroll bookkeeping in [containers.rs](../crates/moonframe-rune/src/render/containers.rs#L456).
The [view](../crates/moonframe-rune/src/lib.rs#L809) removes unmarked
lists. Rune already offers [memo](https://github.com/anomalyco/rune/blob/a8ca769b944598e179f33cc6843629b90e6ca831/crates/rune/src/memo.rs#L541).
Before using it, isolate row construction from that bookkeeping and
establish a version covering the scoped window, inherited style,
interaction state and handlers. A provider revision alone misses local
changes. No production change or upstream request follows from this run.

## What actually requested continuation

The [scratch adapter](../scripts/explorer/rune-idle/host.rs) calls the
pinned host's [Presented::settle](https://github.com/anomalyco/rune/blob/a8ca769b944598e179f33cc6843629b90e6ca831/crates/rune/src/window/presented.rs#L30)
after the frame timer stops. It supplies runtime motion with no separate
window animation, compositor or display link. Recording a presentation
is disabled. We also read the runtime's trace source bits, wake deadline
and pending live state and counted calls to Rune's live waker installed
before the first frame. Provider gates use the test mailbox. No OS event
loop, actual display ticks, desktop provider waker or GPU submissions
ran here.

| Step | Motion source | Host idle | CPU instances | Median paint ms |
| --- | --- | --- | ---: | ---: |
| Right | tracks + scroll | no | 274 | 0.1420 |
| Left | tracks + scroll | no | 299 | 0.1305 |
| Invalidate | tracks | no | 299 | 0.1203 |
| Explicit clean | tracks | no | 299 | 0.1181 |
| First idle decision | none | yes | 295 | 0.1204 |
| Forced after idle | none | yes | 295 | 0.1153 |

After clean we step only while the host says to continue. Steps 1–21
still reported tracks. Step 22 ended motion and returned idle. No
deadline, pending live update or live wake appeared in the samples.
An empty poll requested no work. The driver then deliberately injected
one frame. It still built paint instances and returned idle. None of
these steps from clean onward ran a view, committed or laid out.
The trace identifies the motion category without isolating an individual
track. There is no evidence of a persistent redraw request in this replay.

Outside timing, every measured frame checks both owners' preview glyph
counts against their input revisions, visible thread bounds, focus,
selection, scroll, semantic IDs and queued targets. The original keyboard
activation and effect payload checks still run after the forced frame.

## Reproduction

Apple M4 Max, macOS 27.0.1 (26A434), rustc 1.100.1. Two batches of 16
fresh test processes, sample zero retained but excluded from timing
summaries (30 observations per case). The dev test profile uses
[perf.toml](../scripts/explorer/perf.toml) and Rune frame profiling.
Per-node counting and nested clocks add overhead. Machine activity
outside the coordinated build pause was uncontrolled.

From the repository root with pinned Rune already in Cargo's git cache,
use a fresh directory. The build archives both revisions and overrides
Rune's path for this command only. Cargo warns about the local path to
`procwatch` in the copied manifest. The override uses the same Rune
revision and the build runs with `--locked`. The measured executable's
SHA-256 was `1758f2f30030d1e553efddb3e871a42664be9957718ed69044a1d02816301638`.

```sh
d=$(mktemp -d)
f=scripts/explorer/rune-idle
sh "$f/build.sh" "$d" prepare
sh "$f/build.sh" "$d" build
python3 -B "$f/measure.py" "$d/inbox" "$d/results"
python3 -B "$f/report.py" "$d/results"
python3 -B "$f/report.py" "$f"
```
