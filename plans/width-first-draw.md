# Files when the shell knows the width

A framed [Explorer](../app/mods/explorer/main.luau) now accepts a
`paneWidth` prop in logical points. On **both hosts**, the first draw
of the [fixed-width shell](../crates/moonframe/src/e2e/files_width.luau)
hid the file sizes at 239 and showed them at 240 and 241. The existing
[layout measurement](live-width.md) still takes another draw to respond
when a flexible pane crosses the boundary.

## Passing an allocation

Use the same number for the column's outer width and the mount prop,
including Files' own padding. Keep the mount ID stable.

```luau
ui.column {
    width = width,
    shrink = false,
    ui.mount {
        "explorer",
        id = "files",
        props = { framed = true, id = "files", paneWidth = width },
    },
}
```

A changed prop runs the mounted view during the shell update. Files
uses that width directly and omits the measurement strip. The same
pattern works for any mount that owns a responsive choice. It requires
the parent to know the actual target allocation. If a split, flex
layout or surrounding padding still determines it, omit the prop.
Explorer then uses the previous measured width and keeps the strip
capped at 240. Existing fluid tabs, the sidebar and the pinned
[authoring trials](files-native-review.md) retain their original paths.

A conditional text node alone left an outgoing label visible on Rune.
An empty string in the same slot made the next label grow from a narrow
box. Stretching the entire row shifted the name. The known-width path
keeps one trailing cell per file with a reported size. The cell swaps
text and flexible space, stretches only itself and leaves the name and
icon centered. The hidden branch has no size text in the tree. It keeps
the row's two trailing gaps. No renderer or animation setting changed.

## What was observed

[Raw observations](../scripts/explorer/raw/live/width-first-frames.log)
cover the same 241 → 239 → 240 → 241 → 239 → 241 sequence for the
explicit and measured paths. For each host the first test supplies
the prop and the second omits it. The known-width column tracks both `12 KB` and `0 B`. The
measured column tracks `12 KB` on both hosts.

| Requested | GPUI first width | Rune first width | Known first | Measured first | Both settled |
| ---: | ---: | ---: | --- | --- | --- |
| 239 | 239 | 240.90625 | absent | present | absent |
| 240 | 240 | 239.04688 | present | absent | present |
| 241 | 241 | 240.04688 | present | present | present |
| 239 | 239 | 240.90625 | absent | present | absent |
| 241 | 241 | 239.09375 | present | absent | present |

- [GPUI](../crates/moonframe/src/e2e/explorer.rs) sends the width,
  draws once and reads native inspector records in that update.
  The inspector frame must advance by exactly one. At 240 the first
  `12 KB` box measured 36 × 20 inside the pane. The name and icon
  stayed at (62, 88) and (44, 92.5).
- [Rune](../crates/moonframe-rune/src/tests/explorer.rs) sends the
  width and advances once by 1/60 s, checking for exactly one commit.
  The first label at 240 had a fully visible 54.10 × 20 box at opacity
  1. The box eased to 31.5 × 20 over the following frames. The name and
  icon stayed at (62, 86) and (44, 90.5). The decision tracks the target
  even as the pane travels through fractional widths.
- Both tests select `src/main.rs` by keyboard. They check the selection
  explanation, focus, subsequent keyboard behavior, bounded rows,
  scrolled list start and no further view evaluations after settling.
  GPUI settles separately with four test-driver passes and Rune advances
  30 more frames. These are headless observations. Display presentation,
  unusually long names and arbitrary text scaling remain unverified.

## Cost on 15 December 2026

[900 samples](../scripts/explorer/raw/live/width-first-samples.csv),
macOS, unoptimized builds on a shared machine. Each cell gives p50 / p95
milliseconds over 50 samples after 10 warmups. The median averages
the 25th and 26th sorted samples. The nearest-rank p95 is the 48th. Run order
was GPUI then Rune. One binary per host ran the previous source, the new
source without the prop and the new source with it. Each variant ran
the three scenarios in table order. These are repeated updates without
waiting for animation to settle. The correctness observations above used
separate tests.

| Host | Widths | Before, two draws | Measured, two draws | Known, two draws |
| --- | --- | ---: | ---: | ---: |
| GPUI | 241 repeated | 11.157 / 19.213 | 10.911 / 22.751 | 11.645 / 22.782 |
| GPUI | 240 ↔ 241 | 11.331 / 22.127 | 11.353 / 22.514 | 14.855 / 20.321 |
| GPUI | 239 ↔ 240 | 20.742 / 40.408 | 20.584 / 31.766 | 14.817 / 19.769 |
| Rune | 241 repeated | 4.804 / 12.100 | 4.888 / 5.039 | 4.954 / 10.522 |
| Rune | 240 ↔ 241 | 8.444 / 19.025 | 8.218 / 8.504 | 11.895 / 28.230 |
| Rune | 239 ↔ 240 | 15.282 / 29.796 | 15.183 / 27.423 | 12.016 / 25.937 |

Timing starts before the shell message. GPUI explicitly draws twice,
with an update boundary after each draw that can include deferred work.
Rune calls `frame` twice. On 239 ↔ 240 the first return alone took a
median 15.339 / 15.216 / 9.408 ms on GPUI and 7.287 / 7.232 / 11.118 ms on
Rune in variant order. Rune now does the row work in that first frame.
Both known-width medians exceed 8.33 ms in these debug builds.

Above the threshold the exact prop has a cost. Alternating 240 and 241
ran the shell and Files each time. The capped measurement ran only the
shell. At 239 ↔ 240 all three ran two views. Repeating 241 ran one.
The large tails and shared machine limit timing conclusions.

## Reproduce

Run from the repository root. First restore the [exact-width source](../scripts/explorer/raw/live/width-band-before.patch)
in a temporary file. The [original reverse patch](../scripts/explorer/raw/live/width-first-before.patch)
then reconstructs the pre-change Explorer, including the selection
declarations. Its SHA-256 is
`9a0034f66b1b7e355a03784ca8553ee57c005cbf581554611c28739c882f22d6`.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
work=$(mktemp -d)
export MOONFRAME_EXPLORER_SOURCE="$work/width-first.luau"
export MOONFRAME_EXPLORER_BASE="$work/before.luau"
patch -s -o "$MOONFRAME_EXPLORER_SOURCE" app/mods/explorer/main.luau scripts/explorer/raw/live/width-band-before.patch
patch -s -o "$MOONFRAME_EXPLORER_BASE" "$MOONFRAME_EXPLORER_SOURCE" scripts/explorer/raw/live/width-first-before.patch
for host in moonframe moonframe-rune; do
    set -- --locked -p "$host" --lib
    if [ "$host" = moonframe ]; then
        set -- "$@" --no-default-features --features markdown,alacritty,docs,messaging,studio
    fi
    cargo test "$@" -- explorer::files_known_width_on_first_draw explorer::files_sizes_follow_the_allocated_pane explorer::review --skip module_watcher --nocapture --test-threads=1
    cargo test "$@" -- explorer::files_width_cost --ignored --nocapture --test-threads=1
done
```
