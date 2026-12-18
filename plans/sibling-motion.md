# Does a transition on one row affect its neighbors?

The [single-style test](motion-route.md) changed one full window at a time.
This follow-up changes three keyed Luau rows together. The point of
comparison is whether different policies can coexist in a single draw.

## What changed together

All 12 instant rows were already green at their first changed sample.
On GPUI the default also changed immediately, while every explicit fade
showed intermediate colors. On Rune the default and explicit fade matched
on every recorded grid in every block. Both showed intermediate colors
in five runs. In block 0 all three rows were already green when the first
change arrived. That sample cannot tell us what happened in between.

![All six permutations on each renderer](../scripts/explorer/figures/siblings.png)

Median time from the first observed change anywhere in the group to
stable green was 346.39 ms for the GPUI fade and 420.77 ms for both
moving Rune rows. These intervals include delays between callbacks.
In GPUI block 3, the first changed sample was too subtle to count as a
four-level change. Keeping the two crossings separate also preserved the
GPUI pilot. Use instant feedback on a control whose new state should be
unambiguous. The other rows can still animate on that same update.

## Method

The [review control](../scripts/explorer/sibling-motion/main.luau) receives
one synthetic primary click in the first row. The Luau update changes a
single boolean. The control, its status and a counter all switch from
magenta to green. One has no transition, one inherits the default and
one requests a 300 ms fade. Their labels stay away from the sample area.
A fresh process uses each permutation of the three styles once per host.
Each policy therefore appears twice on the clicked control and twice at
each of the two other positions. The two pilots stay outside that set.

The observer reads three grids of 85 points from one locked buffer, with
64 points between grids. It saves per-channel minima and maxima, changed
point counts, and points moving at least four levels toward green. Each
buffer gets one serial and one callback timestamp shared by all three
rows. The probe retains the samples through at least 1.05 seconds after
the top grid crosses the green threshold. It records the whole stream of
delivered complete buffers in that interval. It cannot count missing or
undelivered frames. A one-sample change means the first observed change
already had the final color.

Each row in [trials.csv](../scripts/explorer/sibling-motion/trials.csv)
uses microseconds from the click unless the column names two boundaries.
The [figure](../scripts/explorer/figures/siblings.svg) uses the earliest
changed callback among the three siblings as zero for each click. This
cancels launch and input delays. Each dot uses the minimum of each color
channel across its grid. The final dot is the first buffer after which
the entire grid stays exactly green. Gaps reflect the callback spacing.
Timing is descriptive. The shared host was also available for builds
during this run. These observations cannot establish physical display
latency, text color behavior or frame pacing on a 120 Hz display.

## Reproduce

Use the same two release executables and catalogue as the
[style study](motion-route.md). From the repository root, point
`stage` to a new directory and run the first command. Copy the directory
to a dedicated macOS guest with permission to capture and post clicks.
Run the remaining commands there with that copy as the working directory.

```sh
python3 -B scripts/explorer/sibling-motion/stage.py "$stage" --binaries target/memory16

shasum -a 256 -c stage.sha256
shasum -a 256 -c toolbox.sha256
swiftc -O -D PIXEL -parse-as-library observe.swift stamps.swift -o pixel
python3 -B run_rows.py -1 > pilot.jsonl
python3 -B run_rows.py 0 1 2 3 4 5 > paired.jsonl
shasum -a 256 -c stage.sha256
cat stage.sha256 > guest.sha256
shasum -a 256 pixel pilot.jsonl paired.jsonl >> guest.sha256
```

The host wrapped each timed guest invocation with
`python3 -B frame-delivery/load.py NEW_LOG COMMAND ...` in the kit,
including pilot and main runs separately. The
[recordings and manifests](../scripts/explorer/raw/sibling-motion/)
retain both logs, their hashes and those of the observer inputs. Preserve
each repeat separately. To replay without a guest, run from the checkout
or extracted archive root.

```sh
python3 -B scripts/explorer/sibling-motion/test_rows.py
python3 -B scripts/explorer/figures/siblings.py > /tmp/siblings.svg
```
