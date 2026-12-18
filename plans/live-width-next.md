# Can layout choose the size column on the first frame?

Keep the [capped measurement](live-width.md) for now. Both wrapped layouts
saved a view evaluation on every 239 ↔ 241 crossing. Neither gave both
hosts the right first frame and an accurate tree. The comparison ran on
temporary copies of `18b130c5`. The live-edit rule and fixtures are unchanged.

## What went wrong

The baseline builds the rows before the strip knows its new width. GPUI
defers the measurement message in [stack_measure.rs](../crates/moonframe/src/render/stack_measure.rs).
Rune reports it from [on_layout](../crates/moonframe-rune/src/render/containers.rs).
Both showed the old result on the first draw in each direction. The shell
view ran once per request. A changed reading also ran the Files view.

- **Strip** offsets the measurement strip 239 points from the left and
  caps its width at one point. Both hosts reported zero even when the
  left edge fell outside the pane at 225 and 218. At 238 ↔ 239 the
  workspace ran one view instead of two. At 239 ↔ 241 it still ran two
  and the first draw remained stale. This changes the meaning of
  `paneWidth` to a bit and splits the threshold across layout and code.
  We did not test subpoint changes or overflow in other parent layouts.
  The result supports a typed threshold notification for clients that can
  accept a frame of delay. It does not solve first-frame visibility.
- **Wrap** uses [flex line breaking](https://www.w3.org/TR/css-flexbox-1/#algo-line-break)
  in a clipped 24-point row. A 160-point growing name plus 56 for size,
  4 for the gap and 20 for horizontal padding fits at 240. GPUI placed
  the two groups at the same y at 240 and 24 points apart at 239 on
  the first draw. Rune kept them together even after settling at 238.
  GPUI grows from the declared width. Rune's `El::grow` sets the flex
  basis to zero.
- **Fixed** uses a 156-point name, a spacer and two gaps. This sacrifices
  room for long names in wide panes. GPUI still wrapped on the first
  draw. Rune moved the label gradually. At 241 → 239 the label top
  went from 87.75 to 88.91 on the first frame and settled at 111.74.
  On the return trip it was still at 110.59 on the first frame.
- Both versions still contained `12 KB` and `0 B` below 240. A layout clip
  does not remove a label from the Workspace tree. A direct-child check
  would miss the newly nested text even when wide. The probe checks the
  nested label too. A future conditional layout needs a shared way to
  report which branch actually participated in layout and inspection.

[Geometry and view counts](../scripts/explorer/raw/width-next/geometry.txt)
come from separate settled transitions. GPUI reads workspace labels after
draw and debug bounds of the wrapped groups. Rune reads runtime element
rectangles, then advances another 30 frames. These are headless observations.
They cannot prove what reached the display or when. An exploratory jump from 241 to 320
points still failed the exact pane-width assertion after 30 Rune frames even
on the baseline. The comparison targets small changes around 240.

## Measurement

Apple M4 Max, macOS 27.0.1, Rust 1.100.1, unoptimized. One test binary per
host, GPUI then Rune. Each ran the columns in order on the same machine
with other work in progress. Compare within a host. Each cell gives p50 /
p95 milliseconds for a shell message and two frames, nearest rank over
50 samples after 10 warmups. GPUI explicitly draws twice and the first
update can include deferred work. Rune advances twice by 1/60 s of simulated
time. The timed sequence alternates widths without waiting for animation
to settle. Repeating 241 still sends a message.

| Host | Widths | Baseline | Strip | Wrap | Fixed |
| --- | --- | ---: | ---: | ---: | ---: |
| GPUI | 241 repeated | 10.13 / 10.77 | 10.38 / 11.49 | 10.14 / 10.90 | 10.57 / 11.43 |
| GPUI | 240 ↔ 241 | 9.97 / 10.59 | 10.29 / 11.19 | 10.23 / 11.03 | 10.22 / 10.86 |
| GPUI | 238 ↔ 239 | 19.19 / 20.17 | 10.20 / 10.68 | 10.49 / 11.17 | 10.12 / 10.93 |
| GPUI | 239 ↔ 241 | 19.07 / 20.06 | 19.02 / 20.95 | 9.69 / 10.31 | 9.86 / 10.81 |
| Rune | 241 repeated | 4.50 / 4.73 | 4.67 / 4.94 | 4.66 / 5.08 | 4.68 / 4.96 |
| Rune | 240 ↔ 241 | 7.81 / 8.27 | 7.79 / 8.00 | 7.50 / 8.17 | 7.57 / 8.04 |
| Rune | 238 ↔ 239 | 13.58 / 14.15 | 7.62 / 8.13 | 7.40 / 8.46 | 7.29 / 7.74 |
| Rune | 239 ↔ 241 | 13.60 / 14.37 | 14.06 / 15.30 | 7.88 / 8.28 | 7.76 / 8.28 |

[Raw samples](../scripts/explorer/raw/width-next/samples.csv) give elapsed
nanoseconds through the first host update and through both frames, plus
the change in Workspace views. Forced draws are independent of that count.
The separate interaction checks mount a sidebar and Files pane with 500
extra entries. They exercise selection, focus or subsequent keyboard input,
wheel scrolling, virtual list start after resize and bounded row construction.
Extra frames after settling ran no further views. This does not measure
idle CPU or count OS wakeups.

The eight probe runs passed the interaction and measurement checks. The
wrapped variants deliberately assert label presence even below 240 so the
failure stays observable. The original checkout also passed all three
non-ignored `explorer::files_` tests. The separate legacy timing experiment
was excluded.

## Reproduce in a disposable directory

From the repository root, apply the measurement patches only to an archive.
The probe reads each variant at runtime. The geometry logs precede the
`sample` lines in each file.

```sh
set -eu
raw=$PWD/scripts/explorer/raw/width-next
work=$(mktemp -d)
git archive 18b130c5 | tar -x -C "$work"
cd "$work"
patch -p1 < "$raw/probes.patch"
cp app/mods/explorer/main.luau base.luau
for variant in strip wrap fixed; do
    patch -o "$variant.luau" base.luau < "$raw/$variant.patch"
done
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe-rune -p moonframe --lib --no-default-features \
  --features moonframe/markdown,moonframe/alacritty,moonframe/docs,moonframe/messaging \
  explorer::files_ --no-run 2> build.log
sed -n 's/.*Executable unittests src\/lib.rs (\(.*\))/\1/p' build.log > binaries
test "$(wc -l < binaries)" -eq 2
while read -r bin; do
    case "$bin" in *moonframe_rune*) host=rune;; *) host=gpui;; esac
    for variant in base strip wrap fixed; do
        unset WRAP STRIP
        case "$variant" in strip) export STRIP=1;; wrap|fixed) export WRAP=1;; esac
        SOURCE="$PWD/$variant.luau" "$bin" explorer::files_sizes_follow_the_allocated_pane \
            --nocapture > "$host-$variant.log" 2>&1
    done
done < binaries
```
