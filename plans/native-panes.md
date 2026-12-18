# What does one changed pane cost its neighbor?

15 December 2026. The [last experiment](frame-work.md) saw one Luau
view run, but could not tell how much work either host repeated for the
other inbox. Both hosts built **39 native rows per side** for a single
update. In both, the unchanged side accounted for roughly half of the
two mounts and 13–14% of the whole headless step. The difference matters
when deciding how much complexity a pane cache can justify.

[Computed medians](pane-measurements.md) · [GPUI timings](gpui-panes.md) ·
[Rune timings and idle](rune-idle.md) · [Shared runtime tests](incremental-validity.md)

## Method

Both probes start from 32ffc78a. Build and time them separately. Each
test process opens two inboxes, scrolls, selects and focuses them, then
admits one provider update at a time. Each timed case has 30 warm
observations in two batches. The runners retain both excluded samples.
The [shared report](../scripts/explorer/panes.py) checks order, counts
and nested timing bounds and computes each fraction before taking the
median. The sibling is left when right changes and vice versa.

GPUI times mount construction during layout request. Rune times the
mount root during native view construction. Row clocks sit inside those
intervals. The GPUI step includes draining the test executor and scene
observation. Rune times a runtime frame and checks the result afterward.
These are within-host comparisons. Neither measures presentation,
hardware input or actual OS wakeups.

## The faster experiment lost content

GPUI built 39 rows although just seven intersected each viewport.
Building only the predicted seven in the unchanged pane won 59 of 60
paired updates at fixed bounds. With both panes unchanged, the forced
refresh median fell from 2.6387 to 0.7708 ms. The experiment knew
which side changed and used the previous bounds. We challenged that
assumption before adopting it.

We [made the shell flexible](../scripts/explorer/gpui-panes/growth.patch),
ran the same input sequence, then grew the test window from 860 × 384
to 860 × 640. We counted distinct thread IDs decoded from avatar paint
quads. Each pane starts partway through a row. The extra 11 points in
one pane miss the next avatar while the other pane's 23 points reach it.
This explains the asymmetric expected counts. Both variants retained
keyboard focus on the left after the last click and needed no new
provider reads. We observed one frame per action.

| Distinct avatar markers | Full left / right | Trim left / right |
| --- | ---: | ---: |
| First frame after growth | 10 / 11 | 7 / 7 |
| Forced refresh afterward | 10 / 11 | 10 / 11 |

The [raw observations](../scripts/explorer/gpui-panes/growth.csv)
show **seven missing markers on the first larger frame**. The next
explicit refresh corrected all seven. This is a correctness failure
of the disposable experiment. The shipped path retains its buffer.
A forced second draw would leave the first frame incomplete.

## What to try next

1. Keep the Luau window buffered. Test deciding which native rows to
   construct once the current clip, scroll offset and row placement
   are known. Use full construction when those bounds are uncertain
   or offscreen rows participate in focus, measurement or animation.
   Require the first resized frame to match the full control. Test
   container growth without a window resize, jumping to the bottom and
   removing a keyed row mid-animation.
2. In Rune, first separate native row construction from scroll extents
   and input registration. Native rows consumed about 95% of native view
   time in this fixture. Check the full scene and action routing on
   each step. The earlier clean step still had animated tracks. All
   32 processes reached the host's idle decision after 22 more simulated
   steps. There is no persistent idle wake demonstrated here.
3. Across hosts, preserve the latest callback and validate the built
   range, hit targets, resolved style, focus and bounds independently.
   The real inbox and Commonplace tests show why provider revision,
   view count and typed row equality each omit essential information.

Both experiments use disposable builds. The evidence points to work
inside the Moonframe adapters. It does not warrant a backend API change
or a new Luau feature yet.

## Reproduce the growth counterexample

The [build script](../scripts/explorer/gpui-panes/build.sh) takes the
same inputs as the fixed-size run with one extra patch. The growth
executable SHA-256 was
`07abd3bb0b5917fc78e78eb39e090751036590caebc2eefdaa1730375ce7b47e`.

```sh
set -eu
d=$(mktemp -d)
p=scripts/explorer/gpui-panes
sh "$p/build.sh" "$d" growth
python3 -B "$p/growth.py" "$d/gpui" > "$d/growth.csv"
cmp "$d/growth.csv" "$p/growth.csv"
```

The comparison reproduces a known failure of the trim experiment.
For a future candidate, require observed to equal expected for every
row, including the first grow on each side.

[Current viewport experiments](current-bounds.md) repeat the growth test,
vary the container inside a fixed window and isolate the effect of Rune
overscan on motion.
