# Can a single Luau style finish on the first changed sample?

The [first-click experiment](first-click.md) found two separate costs.
One is the wait before feedback starts. The other is the time a spring
takes to settle. The [instant feedback tests](instant-feedback.md)
checked the semantics in the renderers. This follow-up checks a real
desktop on each renderer, using the application's public style field.

The only edit to the [fixture](../scripts/explorer/startup-phases/click.luau)
is on the target class.

```diff
-        [".changed"] = { background = "#00ff00" },
+        [".changed"] = { background = "#00ff00", transition = "none" },
```

## Desktop results on 16 December 2026

![One row per process, click to first color change and final green](../scripts/explorer/figures/motion.svg)

The [PNG](../scripts/explorer/figures/motion.png) and
[chart source](../scripts/explorer/figures/motion.py) use callback entry
for both endpoints. Times are medians in milliseconds, eight trials per row.

| Renderer and style | Click to dispatch | Click to first | Click to exact | First to exact |
| --- | ---: | ---: | ---: | ---: |
| GPUI default | 14.91 | 42.07 | 42.07 | 0 |
| GPUI none | 12.41 | 35.95 | 35.95 | 0 |
| Rune default | 40.38 | 65.13 | 498.45 | 431.86 |
| Rune none | 43.88 | 59.86 | 59.86 | 0 |

The last column is the median of each trial's elapsed time. Rune's
default produced 17–25 changed samples before exact green. Each of
the other 24 trials was already green at the first change. Comparing
the two Rune styles within each block, the median advance to exact
green was 438.94 ms. First change moved only 7.86 ms earlier. Dispatch
itself moved 9.28 ms earlier in the paired comparison, before the
changed class was applied. There is no evidence here that disabling
motion accelerated input delivery.

Host load averaged 61.4% busy over the 57.08 s main batch on 16 logical
cores. One-minute load ranged from 22.08 to 36.96. The
[load record](../scripts/explorer/raw/motion-route/paired-load.jsonl)
covers the whole command. The guest ran macOS 27.2 with four virtual
CPUs. Use explicit instant feedback for changes where the final color
carries information immediately. Keep ordinary motion elsewhere.

## What is measured

Each process opens a magenta window. The observer posts one click as
soon as it sees the marker. It measures 85 points per delivered buffer.
The [trial table](../scripts/explorer/motion-route/trials.csv) preserves
the first change, the first green threshold (R and B at most 90, G at
least 200 everywhere) and the first exact green that lasts through the
remaining samples. Each has its own sample ID, callback entry time and
display timestamp relative to posting in µs. The [frame study](frame-delivery.md)
explains why those two clocks must stay separate.

The four pilot launches check the harness. The main set uses eight blocks,
each containing both styles on both renderers, with each combination in
each position twice. Every click has a fresh process and temporary state.
Use within-block differences for paired comparisons. At eight pairs, a
nearest-rank p95 is the maximum. A first changed sample that is already
green excludes intermediate colors **in the recording**. The capture may
miss frames. No physical display, hardware input or user study is involved.

## Reproduction

Use the [pinned builds](launch-memory.md) from the frame-delivery series
for both styles. Keep this run separate from the injected hooks in
[input tracing](input-route.md). In a new directory on the host, prepare
the same observer as for frame delivery.

```sh
kit="$PWD/scripts/explorer"
python3 -B "$kit/frame-delivery/stage.py" "$stage" --binaries target/memory16
cp "$kit/motion-route/motion.py" "$stage/"
cd "$stage"
cp app/main.luau control.luau
cp "$kit/raw/motion-route/toolbox.sha256" .
shasum -a 256 -c toolbox.sha256
python3 -B frames.py stage
```

Copy the stage to a dedicated macOS guest with screen capture and input
already enabled. Compare its files with the
[guest manifest](../scripts/explorer/raw/motion-route/guest.sha256).
Run these commands from the stage in that guest. On the host, wrap each
batch command with `python3 -B frame-delivery/load.py NEW_LOG COMMAND ...`
from the kit, using a separate log for each batch. Preserve the original
logs and hashes under [raw/motion-route](../scripts/explorer/raw/motion-route)
and use new paths for any repeat.

```sh
swiftc -O -D PIXEL -parse-as-library observe.swift stamps.swift -o pixel
python3 -B motion.py -1 > pilot.jsonl
python3 -B motion.py 0 1 2 3 4 5 6 7 > paired.jsonl
```

For offline replay, run these from the repository root. The tests recreate
the staged sources, check individual sample identities, and compare the
regenerated trial table byte for byte.

```sh
python3 -B scripts/explorer/motion-route/test_motion.py
python3 -B scripts/explorer/figures/motion.py > /tmp/motion.svg
```
