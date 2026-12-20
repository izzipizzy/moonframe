# When does a click first change the guest screen?

15 December 2026. **The Rune row started changing sooner than GPUI in
26 of 28 paired warm clicks. Its color spring accounted for the long wait
for the target color.** In the same Rune executable, disabling that spring
advanced the threshold by a median 155.310 ms across matched clicks. The
median change in first response was +0.031 ms, with 14 faster and 14 slower.

## From posting the click to observed color, in ms

| Release arm | First median | First p95 | Threshold median | Threshold p95 | Near target median |
| --- | ---: | ---: | ---: | ---: | ---: |
| GPUI | 40.921 | 53.061 | 40.921 | 53.061 | 40.921 |
| Rune | 28.288 | 47.011 | 187.814 | 261.778 | 362.857 |
| Rune control, default spring | 28.942 | 39.280 | 187.665 | 222.614 | 354.332 |
| Same control, spring off | 29.225 | 40.506 | 29.225 | 40.506 | 29.225 |

All 128 clicks completed. Each arm had four launches of eight clicks. The
table uses clicks 2–8, with nearest-rank p95. The [summary](../scripts/explorer/raw/live/first-pixel.csv)
also reports the first click separately, ranges and paired differences.
Pair by block and click index, subtract, then take the median. Stock Rune
minus GPUI was −15.064 ms at first change and +142.961 ms at the old
threshold. On stock Rune the median interval between those events was
158.333 ms. On GPUI and instant Rune both events occurred on the same
sample every time. The [raw traces](../scripts/explorer/raw/live/first-pixel.jsonl)
include the initial pilot block and identify each binary by SHA-256.

Stock builds match the [earlier study](presentation-study.md). All sessions
granted read and inspection. No pick or ongoing request ran during the main
experiment. The separate [control patch](../scripts/explorer/presentation/color-motion.patch)
sets `tx.color_motion(rune::Spring::NONE)` on press when
`MOONFRAME_INSTANT_LIST` is present. The driver clears it except in the
instant arm. Both control arms share the same binary. Only that comparison
isolates the switch, since sources were changing between builds. No guest
preference or production renderer changed. This result applies to the
clicked row's color, with no claim about other animations.

## What counts as a change

The [fixture](../scripts/explorer/presentation/inbox.luau) toggles row 1
of a 10,000-row virtual list between magenta and green. The guest
[observer](../scripts/explorer/presentation/marker.swift) timestamps just
before posting mouse down and up with CGEvent. It checks the expected
foreground PID and top window at the point. The [sampler](../scripts/explorer/presentation/trace.swift)
uses complete ScreenCaptureKit frames and their display timestamps.
It reads a 17 × 5 grid at four-point spacing centered on (640,116) for
GPUI and (640,84) for Rune. Only numeric summaries leave the guest.

* **First** is the earliest post-click sample with any RGB difference at
  any grid point from the last callback before posting. It has no target
  color gate. All 85 points changed together on every main trial.
* **Broad** requires at least 43 points to move at least four levels in
  a channel toward the target. This agreed with first on all 128 clicks.
* **Threshold** repeats the earlier gate at every point. Green requires
  G ≥ 200 and R,B ≤ 90. Magenta requires R,B ≥ 190 and G ≤ 90.
* **Near** starts the final uninterrupted run within 16 levels of the
  intended RGB in every channel at every point. Recording continues at
  least 250 ms past threshold, then the driver pauses 150 ms. This bounds
  observed convergence only. It cannot establish an exact animation end.

Each trace stores post time and a reference row of display time, R min/max,
G min/max and B min/max. Subsequent rows append changed and directionally
changed counts. Times are microseconds on the guest's monotonic clock.
Display times can be ahead of the callback. In 87/128 main trials the
reference was delivered before posting but stamped later, by up to
13.049 ms. It always had the exact starting color. All subsequent samples
are strictly later than both timestamps. No offset correction was made.

We used the reserved macOS 27.2 (26B123) VirtualMac on M4 Max, four virtual
CPUs, 8 GiB, one 1280 × 720 point display at 2×. A separate 4 × 4 guest
panel changed every 16 ms during input to keep the compositor running.
A host build overlapped the start. Every Rune launch logged the same native
menu ownership warning. The observer can miss intermediate frames. These
are guest compositor observations, no measurement of physical input,
scanout, dropped frames or compliance with a 120 Hz budget.

## Active explanations during clicks

A separate [recording](../scripts/explorer/raw/live/first-pixel-active.jsonl)
and [summary](../scripts/explorer/raw/live/first-pixel-active.csv) compare
two launches per arm in reverse order across blocks. All 64 clicks passed.
Both arms invoke Inspect on row 2, pick row 1, verify a current capture
and query it once before timing. Active adds three sequential query and
revision-guarded explain pairs after each click, with 10 ms pauses between
pairs. Each request record holds query start, explain start, finish and
a stale flag. All 96 explanations agreed with their query on selected
state, none went stale, and the first pair finished before the first color
change on all 32 active clicks. The fixture changes a style class, so this
agreement alone cannot verify the color. The picked GPUI overlay tints
the row. We allow 20 levels for starting and near colors in both picked
arms. First still uses actual measured RGB and threshold stays fixed.

| Host | Quiet first median | Active first median | Paired first change (range) | Paired threshold change |
| --- | ---: | ---: | ---: | ---: |
| GPUI | 42.935 | 47.899 | +1.326 (−15.915 to +13.612) | +1.326 |
| Rune | 31.645 | 26.945 | −3.793 (−15.145 to +18.893) | +1.103 |

Values are ms, active minus quiet, 14 warm pairs per host. Both directions
occurred on each host. Two launches per condition give little precision
on request overhead. No reload or live edit ran here.

## Reproduce

Use the [staging commands](presentation-study.md#reproduce) through creation
of `$dir/toolbox`. From the same shell in the repository root, build the
extra control from a private copy. Keep the copy outside the guest bundle.

```sh
w=$(mktemp -d)
mkdir -p "$w/isolated/crates"
ln -s "$PWD/app" "$w/isolated/app"
for crate in "$PWD"/crates/*; do
    if [ "${crate##*/}" = moonframe-rune ]; then
        cp -R "$crate" "$w/isolated/crates/"
    else
        ln -s "$crate" "$w/isolated/crates/"
    fi
done
patch -d "$w/isolated" -p1 < "$p/color-motion.patch"
cp "$p/isolated-rustc" "$w/wrapper"
RUSTC_WORKSPACE_WRAPPER="$w/wrapper" cargo rustc --locked --release \
    -p moonframe-app --no-default-features --features rune \
    --example window_agent -- -C linker="$PWD/$p/clang"
cp target/release/examples/window_agent "$dir/rune-control"
cp "$p/inbox.luau" "$p/trace.swift" "$p/first_pixel.py" "$p/pick_fixture.py" "$dir/"
```

Confirm the wrapper printed “building experimental Rune control”. Transfer
only the staging directory to a reserved, already authorized, isolated
VirtualMac. **These commands post real clicks. Run only inside the guest**
from the private staging folder. Keep stderr, stop on failure and run the
main series before changing the staged fixture for the picked series.

```sh
set -eu
swiftc -O -parse-as-library -D PIXEL marker.swift trace.swift -o pixel
python3 -B first_pixel.py gpui rune control instant > first-pixel.jsonl
python3 -B first_pixel.py instant control rune gpui >> first-pixel.jsonl
python3 -B first_pixel.py rune gpui instant control >> first-pixel.jsonl
python3 -B first_pixel.py control instant gpui rune >> first-pixel.jsonl
python3 -B pick_fixture.py
swiftc -O -parse-as-library -D PIXEL -D PICK marker.swift trace.swift -o pick
for item in gpui:quiet gpui:active rune:active rune:quiet \
            rune:quiet rune:active gpui:active gpui:quiet; do
    python3 -B first_pixel.py --pick "${item#*:}" "${item%:*}"
done > first-pixel-active.jsonl
```

Copy the two recordings out, verify their hashes, remove guest staging and
release the guest. The original marker build without flags retains the
earlier protocol. Replay the archived results offline from the repository
root, or substitute the directory containing the new recordings for `r`.

```sh
p=scripts/explorer/presentation
r=scripts/explorer/raw/live
uv --no-config run --no-project python -B "$p/pixel_report.py" "$r/first-pixel.jsonl"
uv --no-config run --no-project python -B "$p/pixel_report.py" --pick "$r/first-pixel-active.jsonl"
uv --no-config run --no-project python -B -m unittest discover -s "$p" -v
```
