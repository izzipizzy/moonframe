# Let the shell pass the layout decision

At 240 ↔ 241 points both hosts now run **one Luau view instead of two**
when the shell passes the Files size decision. The shell still resizes
the column and the host still lays it out. Explorer keeps its row tree
and selected action revision. Crossing the threshold still runs both
views in the first draw.

## Contract

[Explorer](../app/mods/explorer/main.luau) declares its minimum once.
The same constant controls its measured strip, exact-width comparison and
the `sizeMinWidth` default it publishes on the `mod:explorer` entry in
`app.kinds`. A [fixed-width shell](../crates/moonframe/src/e2e/files_band.luau)
reads the default in its view and supplies only `showSizes` to the mount.

```luau
-- minimum comes from the matching kind's props.sizeMinWidth.
local showSizes = if type(minimum) == "number" then width >= minimum else nil
return ui.column {
    width = width,
    shrink = false,
    ui.mount {
        "explorer",
        id = "files",
        props = { framed = true, id = "files", showSizes = showSizes },
    },
}
```

For a framed instance, a valid exact `paneWidth` takes precedence. A
boolean `showSizes` also bypasses measurement, including when false.
If neither is supplied, the old capped measurement still applies. Fluid
tabs keep that path. The sidebar still omits sizes. The new caller is
a test shell. No production shell switched modes.

This pattern fits a parent that knows the allocation and a child that
only needs a choice. Keep the ID and all other props stable. A parent
that also passes changing pixel dimensions will invalidate the child on
each step. The shell reads `app.kinds`, so changes to that list can
invalidate the shell. Only use this lookup for a module that publishes
the relevant metadata.

## Correctness

The [GPUI](../crates/moonframe/src/e2e/explorer.rs) and
[Rune](../crates/moonframe-rune/src/tests/explorer.rs) tests select
`src/main.rs` by keyboard, then request
241 → 240 → 241 → 239 → 238 → 239 → 240 → 239 → 241. They check the
first draw before settling and check again after settling. GPUI reads
the native inspector at frame +1 inside the draw update. Rune advances
one simulated frame and checks commit +1.

- At 238 and 239, neither `12 KB` nor `0 B` was present. At 240 and 241,
  both were visible, including the first 239 → 240 draw. GPUI recorded
  a 36 × 20 box for `12 KB`. Rune recorded a fully visible 54.10 × 20 box
  at opacity 1 while the pane was still moving through 239.04688.
- The name and icon stayed fixed on both hosts. The selected item,
  filter focus, subsequent keyboard navigation, scrolled list start
  and bounded row construction survived.
- The [frame log](../scripts/explorer/raw/live/width-band-frames.log)
  records geometry and selected action revisions. Each `width-band`
  line gives host, target, whether the decision changed, views through
  the first draw and through settle, previous revision and new revision.
  The view counts were 1/1 within a band and 2/2 across bands. The
  revision changed only on crossings. No extra views ran at settle.
- A separate GPUI fixture changed the module minimum to 242 and left
  the shell untouched. Sizes stayed hidden at 241 and appeared at 242.
  Both original contracts and the pinned author submissions also passed.

## Cost

The [1,200 samples](../scripts/explorer/raw/live/width-band-samples.csv)
were collected on macOS in unoptimized builds on a shared machine.
Each host ran the previous exact-width source, the new source with
exact width and the new source with a boolean, in that order. GPUI ran
first. Each case alternated the stated widths without waiting for
motion to settle. Values are milliseconds, median / nearest-rank p95
over 50 samples after 10 warmups. The median averages samples 25 and 26
in sorted order. The p95 is sample 48.

| Host | Widths | Previous exact, first | Current exact, first | Boolean, first |
| --- | --- | ---: | ---: | ---: |
| GPUI | 241 repeated | 5.212 / 5.639 | 5.062 / 5.397 | 5.183 / 5.681 |
| GPUI | 240 ↔ 241 | 8.306 / 8.739 | 8.095 / 8.527 | 4.912 / 5.340 |
| GPUI | 238 ↔ 239 | 8.484 / 8.858 | 8.612 / 9.532 | 5.324 / 5.891 |
| GPUI | 239 ↔ 240 | 8.690 / 9.490 | 8.672 / 9.059 | 8.750 / 9.200 |
| Rune | 241 repeated | 3.489 / 3.830 | 3.731 / 4.091 | 3.792 / 4.161 |
| Rune | 240 ↔ 241 | 10.284 / 10.821 | 10.172 / 10.722 | 7.007 / 7.356 |
| Rune | 238 ↔ 239 | 9.971 / 10.631 | 10.109 / 10.692 | 7.030 / 7.432 |
| Rune | 239 ↔ 240 | 10.241 / 10.695 | 10.382 / 10.646 | 10.324 / 10.906 |

For 240 ↔ 241, median time through two draws fell from 12.649 to
9.463 ms on GPUI and 10.997 to 7.842 ms on Rune with the current
source. For 239 ↔ 240 the first return remained over 8.33 ms on both.
Repeated 241 already ran one view with either contract.

The timers start before sending the shell width. GPUI returns after
an explicit draw and update boundary, which may include deferred work.
Rune returns after one `frame` call. The CSV also times a second draw
from the same start and records the total change in `views_run`.
Geometry and semantic inspection run separately. These are headless
observations. They do not measure display presentation, idle work,
other font scales, or the cost of much larger kind lists.

## Reproduce

From the repository root, restore the [previous source](../scripts/explorer/raw/live/width-band-before.patch)
in a temporary directory. Its SHA-256 is
`76024d16e5f8a6463565df9270b1aead4576c4de63f0dfaef877be517605cc9f`.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
export MOONFRAME_EXPLORER_BASE="$(mktemp -d)/width-first.luau"
patch -s -o "$MOONFRAME_EXPLORER_BASE" app/mods/explorer/main.luau scripts/explorer/raw/live/width-band-before.patch
for host in moonframe moonframe-rune; do
    set -- --locked -p "$host" --lib
    if [ "$host" = moonframe ]; then
        set -- "$@" --no-default-features --features markdown,alacritty,docs,messaging,studio
    fi
    cargo test "$@" -- explorer::files_width_band_ explorer::files_known_width_on_first_draw explorer::files_sizes_follow_the_allocated_pane explorer::review --skip module_watcher --nocapture --test-threads=1
    cargo test "$@" -- explorer::files_width_band_cost --ignored --nocapture --test-threads=1
done
cargo test --locked -p moonframe-docs --example live_edit -- explorer::tests
```

The [earlier timing recipe](width-first-draw.md#reproduce) now restores
both previous files. The intermediate file matched the saved bytes and
the second patch reproduced the original SHA-256. A separate
[900-sample replay](../scripts/explorer/raw/live/width-band-replay.csv)
uses those sources with the original measured and exact-width shells.
The earlier benchmark archive remains unchanged.
