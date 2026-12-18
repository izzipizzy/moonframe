# What counted as a frame between two clicks?

[Two runs, 32 windows](../scripts/explorer/raw/notify-repeat/windows.csv) ·
[Paired chart](../scripts/explorer/figures/cadence.png) ·
[Original measurements](notify.md) ·
[Replay](../scripts/explorer/notify-repeat/report.py)

With motion off, each original window committed 72 drawables in 24 complete
click intervals. Every revised window committed 48. This held in all eight
pairs across two runs. The result is one fewer submission per action.
The larger percentage in the earlier study comes from counting only the
part of each interval **after** the observer saw the new color.

## Two clocks, three ways to count

Both rounds used the exact same guest archive, including the two development
executables. Both executed Rune. Each row combines four process pairs in a
single round and motion setting. All 864 color checks passed. The repeat
overlapped other compilation. In its first pair, the 24 click intervals
took 6.24 and 5.08 seconds. Keep that pair in the comparison.

| Round and motion | Observed | Matched | Complete |
| --- | ---: | ---: | ---: |
| First, off | 189 → 92 | 189 → 92 | 288 → 192 |
| Repeat, off | 187 → 95 | 187 → 95 | 288 → 192 |
| First, on | 668 → 699 | 661 → 691 | 801 → 818 |
| Repeat, on | 603 → 620 | 581 → 602 | 730 → 752 |

* **Observed** starts at the callback that witnessed a changed color and
  ends just before the next click post, as in the [first study](notify.md).
* **Matched** shortens each of the two corresponding observations to the
  shorter duration in native ticks. This exploratory check controls for
  unequal observation lengths. It leaves the starting animation phase
  and load uncontrolled.
* **Complete** counts every Metal commit starting at post 3 and stopping
  just before post 27. This includes work before the observer callback.
  The final quiet period is outside all three counts.

Motion on produced more matched submissions in seven of eight pairs.
Matching duration alone did not remove the difference. The median
within-window gap between commits, taking one vote per window, fell from
17.14 to 16.77 ms in the first run and from 17.50 to 17.22 ms in the
repeat. The 25 ms column is a descriptive count of long gaps. It has no
connection to a measured display deadline. The revised branch skips a
wake only with motion off. This comparison cannot distinguish a change
in animation cadence from run-to-run scheduler variation or prove that
the animation looked smoother.

With motion off, final submissions fell from two to one per window again.
No window in either round submitted 500 ms or more after the last witness.

## How much did two identical builds vary?

For the [third run](../scripts/explorer/raw/notify-same/windows.csv)
we put the **same revised Rune executable** in both slots of the
[package](../scripts/explorer/raw/notify-same/payload.sha256).
The names before and after now refer only to those slots. Alternating
the order and replaying the same schedule yielded 432 correct colors
with all view records present.

| Motion | Matched | Complete |
| --- | ---: | ---: |
| Off | 89 → 94 | 192 → 192 |
| On | 680 → 676 | 814 → 818 |

With motion off, every launch again had exactly two submissions per
complete interval. The observer can still divide those submissions
differently. With motion on the four matched changes were 0, −2, −4,
+2. That variation was smaller in aggregate than the +30 and +21 in
the two version comparisons. Four control pairs on a later run cannot
rule out load or scheduling. Next, interleave the control with both
versions and count distinct changed images per active animation.

To reproduce, use [stage.py](../scripts/explorer/notify/stage.py)
with copies of the revised executable as both inputs. Check the
[transfer hash](../scripts/explorer/raw/notify-same/deploy.log) against
[packaging](../scripts/explorer/raw/notify-same/package.log) and replay
with `python3 -IB scripts/explorer/notify-repeat/report.py --same`.
[Checksums](../scripts/explorer/raw/notify-same/SHA256SUMS) cover both
raw batches, driver outputs and the regenerated window table.

## Missing records and reproduction

The second run lacked one checked Luau view line in each of two revised
windows (launch 1 click 12 and launch 2 click 22). Both still had complete
native receipts and Metal logs. The replay checks the actual colors, event
order, observed clicks, style, transfer hashes, interval bounds and available
view records. It leaves reader linkage blank for the entire affected
windows. The remaining 30 windows each linked 24 warm draws.

Run `python3 -IB scripts/explorer/notify-repeat/test_report.py` offline.
For a new repeat start with the byte-identical payload from [notify](notify.md)
and follow its guest steps for start, deploy, first, second and finish.
The transfer SHA-256 in each deploy log identifies the input. Preserve
[the first batch](../scripts/explorer/raw/notify-repeat/first.jsonl),
[the second batch](../scripts/explorer/raw/notify-repeat/second.jsonl)
and their [checksums](../scripts/explorer/raw/notify-repeat/SHA256SUMS).
The repeat used a fresh claim and the final step restored and released
the guest.
