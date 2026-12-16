# File sizes in a live Files pane

A framed [Explorer](../app/mods/explorer/main.luau) shows a supplied size,
including zero, from 240 logical points. The sidebar never shows sizes.
A zero-height empty row stretches between the pane edges, including padding,
up to 240 points. It floats after the existing children so the input and list
keep their positions and only the list handles vertical scrolling.

The existing `measure = { pane = true }` sends the owner the strip width
in rounded logical points. `state.paneWidth` is that **capped** reading.
It survives reload. Until the first reading, sizes stay hidden. A measurement
does not request provider data. Rune uses its layout callback for empty
measured stacks only. Populated stacks still need scroll and child geometry.
Rune reports layout changes over half a point, so subpoint transitions
are outside these tests. Neither host installs a timer.

## What the two hosts drew

The tests mount the real mod twice in a fixed window. They expand src,
select src/main.rs through the filter, resize, exercise the keyboard and
wheel, and check that extra frames at rest cause no more workspace views.
GPUI reads the laid-out pane and the list's text nodes immediately after
draw, before deferred delivery. Rune reads runtime elements after one frame.
Neither observation measures physical presentation.

| Pane change | First draw on both | Settled on both |
| --- | --- | --- |
| 241 → 239 | 12 KB, 0 B | hidden |
| 239 → 240 | hidden | 12 KB, 0 B |
| 240 → 241 | 12 KB, 0 B | 12 KB, 0 B |
| 239 → 241 | hidden | 12 KB, 0 B |

The first draw uses the preceding layout. Changes under the cap still
invalidate the Files view, even if both widths are narrow. Avoiding that
work would require reporting just the threshold crossing or making the
decision during layout.

## Which Files draw did we inspect?

The [revision trace](../scripts/explorer/raw/live/files-revisions.csv)
records two keyboard stops and five resizes per host on 15 December.
Both hosts selected the same file with Down twice and Enter. On Down
the highlight came from `keyboard_cursor`. Enter changed the explanation
to `selected_item` and advanced the owner revision while the selected bit
stayed true. An observer watching just that bit would miss this change.
The [shared test](../crates/moonframe/src/e2e/files_frame.rs) queries the
action and explanation under the same workspace borrow.

| Requested change | GPUI first width | Rune first width | 12 KB on first draw | After settling |
| --- | ---: | ---: | --- | --- |
| 241 → 239 | 239 | 240.90625 | present | absent |
| 239 → 240 | 240 | 239.04688 | absent | present |
| 240 → 241 | 241 | 240.04688 | present | present |
| 241 → 239 | 239 | 240.90625 | present | absent |
| 239 → 241 | 241 | 239.09375 | absent | present |

On both hosts, each first sample still carried the previous Files revision.
All four label changes coincided with a new revision by the settled sample.
The 240 → 241 resize reused the revision. The full pane changed while the
measurement stayed capped. An owner revision alone cannot identify a
native layout. Compare revisions only within one host run.

GPUI reads built labels inside the first draw update and the pane's debug
bounds immediately afterwards. Rune checks the native layout target against
the request, then reads the interpolated rectangle and runtime text after
one simulated frame. At 239 the first Rune rectangle was still wider than
240. GPUI had already reached 239. The same label can therefore disagree
with the requested width on both hosts and with the observed rectangle on
only one of them. Rune checks positive clipped label area after settling.
GPUI label presence here says nothing about clipping. Both probes run in
headless tests, with no compositor or timing claim.

Reproduce from the root using a debug build. Keep lines starting with
`files-frame,` in order and remove that prefix for the CSV rows.

```sh
cargo test --locked -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging,studio -- explorer::files_sizes_follow_the_allocated_pane --nocapture
cargo test --locked -p moonframe-rune --lib -- explorer::files_sizes_follow_the_allocated_pane --nocapture
```

## Rune cost

One unoptimized macOS run, same test binary, 8a0941ac Luau then current
Luau. Each sample includes sending a shell width and two headless frames,
with 10 warmups and 100 samples per case. Both panes use a virtual list
with 500 additional files. Times are median / p95 in milliseconds.

| Width | Before | After |
| --- | --- | --- |
| 241 repeated | 4.56 / 4.91 | 4.41 / 4.80 |
| 240 ↔ 241 | 7.26 / 7.77 | 7.23 / 7.73 |
| 239 ↔ 241 | 6.78 / 7.58 | 12.65 / 13.51 |

An earlier uncapped run took 13.28 ms median at 240 ↔ 241 against
7.07 ms before. Capping avoids that extra view evaluation above the
threshold. The crossing remains expensive. This compares the component
in one host build and cannot isolate renderer overhead or establish
release frame rates. The benchmark prints raw samples in nanoseconds. Keep the
[uncapped run](../scripts/explorer/raw/live/uncapped.csv) and the
[capped run](../scripts/explorer/raw/live/capped.csv) separate. Each has
its own baseline. Compare the changes within each run.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe-rune -p moonframe --lib --no-fail-fast explorer::files_ -- --nocapture
base=$(mktemp)
git show 8a0941ac:app/mods/explorer/main.luau > "$base"
MOONFRAME_EXPLORER_BASE="$base" cargo test --locked -p moonframe-rune -p moonframe --lib explorer::files_resize_cost -- --ignored --nocapture
```
