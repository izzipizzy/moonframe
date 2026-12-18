# How click timing changes the measured response

17 December 2026 · [Matched clicks](../scripts/explorer/tables/reader-spacing.csv) ·
[Raw measurements](../scripts/explorer/raw/reader-offset/) ·
[Plot](../scripts/explorer/figures/offset.svg)

A 65 ms sleep after a color receipt did not hold the next input at a
fixed time relative to the display label. The [first study](reader-alternate.md)
recorded gaps from 52 to 84 ms between that label and the next warm post.
The [instrumented repeat](reader-display.md) gave us both timestamps
and the exact traversal associated with the click.

Let P be the post and D the stream's display label on a click. Let L be
the previous click's display label. The measured response is D − P,
equivalently (D − L) − (P − L). With equal gaps between markers, a post
1 ms later necessarily looks 1 ms faster. This identity holds even when
the reader took longer. We matched each pair by selection and treated
intervals within 2 µs as equal to allow for rounding to whole microseconds
in the original records. We retained every pair, including unequal gaps.

## Scheduled control

The follow-up reuses the same binaries, observer and guest payload as
the instrumented repeat. Only the [driver](../scripts/explorer/reader-offset/prepare.py)
changes. The driver waits outside the application until the previous
display label plus 100,000,000 or 108,333,333 ns. This changes the
requested time by about half of a 60 Hz period. The event still passes
through the observer's process and window checks. The [samples](../scripts/explorer/raw/reader-offset/samples.csv)
retain the actual post, target and overshoot. No draw is discarded for
posting late.

Each of eight windows per host contributes 24 warm clicks. The target
alternates by group of four and the starting target flips for the last
four launches. Both arms use each target six times per window, with the
same three draws per selection. Match clicks two positions apart within
a group. The [paired changes](../scripts/explorer/reader_timing.py) use
current minus prior in microseconds, giving each launch one vote. The
earlier reader-specific reports use the reverse sign for savings.
Each schedule has its own windows. Differences between sessions can
reflect machine load and event delivery as well as the schedule.

## What changed

All 432 clicks in the 16 measured windows produced the expected colors.
Across the 384 warm posts the median overshoot was 5.937 ms and the
nearest-rank p95 was 8.487 ms. The maximum was 13.727 ms. The requested
shift was 8.333 ms, so the two schedules overlap in practice. The
observer could set a deadline but could not guarantee a display phase.

| Host | Target, ms | Read Δ, µs | Post to label Δ, µs | Equal intervals |
| --- | ---: | ---: | ---: | ---: |
| GPUI | 100 | −316 | −662 | 37/48 |
| GPUI | 108.333 | −340 | +298 | 31/48 |
| Rune | 100 | −293 | +817 | 47/48 |
| Rune | 108.333 | −278 | −194 | 48/48 |

Pooling the 12 pairs per launch before taking the eight launch medians
gives read changes of −296 µs on GPUI and −290 µs on Rune. The
corresponding post-to-label changes are −533 µs and +351 µs. Among
pairs with a faster read, 37/72 on GPUI and 35/69 on Rune had a shorter
post-to-label delay. The change in that delay reversed sign on both
hosts when split by target. In the Rune 108.333 ms group, all 48 pairs
had equal marker intervals. Input spacing alone accounts for their
measured differences to within 2 µs.

Keep the checked reader for the repeated reduction in traversal cost.
For a claim about frame delivery, carry the draw identity through
renderer submission and compare missed deadlines at a known refresh
rate. Keep the guest timings as a record of what the stream observed.
They cannot establish when the pixels appeared on a physical display.

## Reproduction

Use the [stage and build steps](reader-display.md) to produce a fresh
payload in the same checkout. A new build will have different executable
hashes. Keep those in a separate study. This kit checks the exact inputs
of this run. The paired Mac used macOS 27.0.1 on Mac16,5. The dedicated
guest ran macOS 27.2, 1280 × 720 logical points at 2×. The session
resumed after transient guest connection resets. [Startup](../scripts/explorer/raw/reader-offset/start.log),
[host load](../scripts/explorer/raw/reader-offset/host.log) and
[guest receipts](../scripts/explorer/raw/reader-offset/finish.log)
are retained. Only the guest received events.

With the original tar available, use a new empty directory W after both
the native and reader trials have released the guest. The two handoff
markers in the parent of W are native.release and live.go. Check the
guest lease before launching. Run finish for cleanup even on failure.

```sh
K=scripts/explorer
python3 -IB "$K/reader-offset/prepare.py" "$ORIGINAL_TAR" "$W"
for step in start deploy pilot first second finish; do
    python3 -IB "$K/reader-display/guest_display.py" "$W" "$step"
done
python3 -IB "$K/reader-offset/test_report.py" --csv "$W"
```

For offline verification run the following from the checkout or extracted
archive. The [replay](../scripts/explorer/reader-offset/test_report.py)
checks the unchanged build hashes, regenerated driver, guest transfer,
order and schedule against both captures and input. The two pilot windows
stay separate from the reported measurements.

```sh
python3 -IB scripts/explorer/reader-offset/test_report.py
python3 -B scripts/explorer/benchmark_archive.py --replay
```
