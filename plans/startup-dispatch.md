# Clicking during launch and one second later

16 December 2026 · [Guest traces](../scripts/explorer/raw/startup-dispatch/) ·
[Replay](../scripts/explorer/startup-dispatch/report.py) ·
[Distributions](../scripts/explorer/startup-dispatch/summary.csv)

## Findings

**Waiting one second did not reliably speed up combined Rune.** Its
first changed patch arrived sooner in four of eight paired blocks and
later in four. The median paired change was +0.9 ms. Time to dispatch
fell by 4.4 ms at the paired median, also split four each way. The
serial Rune builds showed a more consistent drop before dispatch, but
part of that saving was lost between dispatch and display.

Medians in ms. Each cell shows no added wait / one-second wait.
The last column gives the median paired change in total time from
posting to first visible response. Component medians need not add.

| Build | Post to dispatch | Dispatch to first change | Post to first change | Post to exact green | Paired change |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rune parallel deferred | 54.7 / 27.3 | 43.1 / 42.0 | 96.8 / 77.7 | 581.1 / 494.4 | +0.9 |
| Rune serial deferred | 68.8 / 29.5 | 27.8 / 53.8 | 107.6 / 70.5 | 560.6 / 478.2 | +7.5 |
| Rune serial eager | 56.0 / 17.2 | 31.7 / 56.1 | 82.3 / 74.8 | 558.7 / 483.8 | −8.3 |
| GPUI parallel deferred | 24.2 / 22.4 | 41.9 / 63.4 | 66.9 / 89.7 | 66.9 / 89.7 | +36.5 |

### What happened to the previous slowdown?

Replaying the [earlier traces](../scripts/explorer/raw/launch-memory/launch.jsonl)
by block puts most of the earlier paired increase before shell dispatch.
In block 5, the largest combined versus eager difference, 232.5 of the
235.8 extra ms elapsed before dispatch. Only 3.2 extra ms followed.
Across eight blocks the median post-dispatch increase was 3.5 ms.

The new immediate comparison against eager serial gave +17.2 ms to first
change (five slower) and +12.0 ms to dispatch. The post-dispatch portion
grew in all eight pairs by a median 8.6 ms. Against **deferred** serial,
the immediate differences were +14.6 ms to first change and +4.3 ms to
dispatch. After waiting, the same comparison gave −4.0 and +3.4 ms.
The latter dispatch gap ranged from −201 to +995 ms. The data do not
establish a persistent dispatch penalty from parallel catalogue work.

The longest combined Rune response with no extra wait took 563.6 ms
(block 2), including 413.5 ms before dispatch. With a wait it took
1175.4 ms (block 3), including 1039.8 ms before dispatch. On that trial
the ready callback started 990.8 ms **before** posting. Four immediate
combined Rune sends preceded callback entry. Callback entry therefore
cannot be used as an input gate. Across all 64 clicks the longest shell
settle was 1.57 ms. The next useful trace would timestamp native event
receipt and entry to the renderer's input handler to separate delivery
and scheduling from work inside that handler.

### Limits

Concurrent builds and guest scheduling varied substantially. Without a
sleep, the display marker preceded posting by 59–1517 ms. With a sleep
the range was 1024–2191 ms. The observer's checks and callback delivery
take time. The added sleep itself took 1000–1545 ms. All trials remain
in the table. A post hoc check retained only pairs posted in the first
and second seconds after display respectively. Six combined Rune pairs
remained (blocks 0, 1, 4–7), still split three each way for first change
with a paired median of +0.9 ms. This check cannot remove varying load.
Eight blocks are too few for reliable tail estimates. Maximum observed
clock bracket width was 442 µs and offset drift was 215 µs.

## Design

The [previous study](launch-memory.md) found an extra 67.5 ms between
posting and first change for combined Rune versus eager serial. The
median paired increase before shell dispatch was 61.6 ms. This follow-up
varies when the first click is posted within **each** build.

Each block has eight new processes. Four configurations run once without
an added wait and once with a one-second sleep just after receiving the
marker and sampling RSS. Each position and each within-block directed
neighbour pair occurs once across the [eight orders](../scripts/explorer/startup-dispatch/dispatch.py).
Two combined Rune pilots stay separate. Subtract within each block,
then take the median. A difference of medians can give a different answer.

The [same release binaries](launch-memory.md#replay-and-provenance),
248-component toolbox, synthetic Luau column, startup tracing,
resident memory reads and guest observer apply throughout. Eager and
deferred serial Rune share one binary. Only deferred serial sets
MF_DEFER_DEMOS=1. Combined Rune and GPUI use the parallel catalogue
and defer demos. The earlier six-file overlay includes other changes.
No rebuild or application edits were needed.

The observer checks the target PID and foreground window before posting
a down/up pair in the guest. The [color trace](first-click.md#what-the-observer-measures)
uses display timestamps on complete ScreenCaptureKit frames. First change
requires a changed patch across all 85 sample points and agreement with
the broad color gate. Exact green is the start of the final uninterrupted
run of matching samples. Each trace extends at least 650 ms past threshold.
The guest cannot establish physical scanout timing or display throughput.

Dispatch ends at the shell send stamp. It includes OS delivery, queueing
and input handling. Dispatch to first change includes shell, renderer and
display work. Shell settle is the interval from send to its settled stamp.
Use the wall-clock offset bracketed with monotonic reads just before
requesting the click. Rune's ready stamp marks entry to the
[on_ready callback](../crates/moonframe-rune/src/launch.rs#L417).
It precedes the Dock icon call and a requested update. Negative
ready-to-dispatch values mean the send stamp came first.

## Reproduction

Stage a private copy of target/memory16 in an authorized, isolated
macOS guest plus scripts/explorer/startup-dispatch/dispatch.py.
Check the [pinned hashes](../scripts/explorer/raw/launch-memory/host.sha256)
first. Run the four guest commands separately, each bounded by 240 s.
Keep fresh outputs and record checksums after both batches.

```sh
swiftc -O -D PIXEL -parse-as-library first.swift trace.swift -o pixel
python3 -B dispatch.py -1 > pilot.jsonl
python3 -B dispatch.py 0 1 2 3 > blocks-a.jsonl
python3 -B dispatch.py 4 5 6 7 > blocks-b.jsonl
shasum -a 256 gpui gpui-parallel rune rune-parallel app/main.luau run.py run_native.py measure.py first.swift trace.swift pixel dispatch.py dispatch_trial.py pilot.jsonl blocks-a.jsonl blocks-b.jsonl > guest.sha256
```

Replay offline from the repository root. The CSV gives microseconds,
sample counts and the number below zero. The delay effect subtracts
the control's paired delay change from combined Rune's paired delay
change within each block.

```sh
python3 -IB scripts/explorer/startup-dispatch/report.py
python3 -IB scripts/explorer/startup-dispatch/report.py --trials
python3 -IB scripts/explorer/startup-dispatch/report.py --sensitivity
python3 -B scripts/explorer/startup-dispatch/test_report.py -v
```

The trials option emits both studies in their original orders with
separate study labels. The sensitivity option lists retained block
numbers. [Run notes](../scripts/explorer/raw/startup-dispatch/notes.txt)
record staging retries, the sleep overshoot and the guest environment.
