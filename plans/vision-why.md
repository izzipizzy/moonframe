# Why the size is missing

At 239 points, the [Explorer](../app/mods/explorer/main.luau#L378)
builds a selectable file row without a size label. Pick that row and
query its current revision. With inspection authorized,
[Workspace::explain_action](../crates/moonframe-core/src/workspace/explain.rs#L131)
returns this `declared.layout` for a sized file in a pane supplied by prop.

```json
{
  "feature": "file_size",
  "input": "prop",
  "width": 239,
  "comparison": "<",
  "minimum": 240,
  "shown": false,
  "line": 378,
  "minimum_line": 16
}
```

[ui.width_decision](../crates/moonframe-core/src/prelude.luau#L147) produces
one immutable value. Explorer reads its flags once per pane. The same value
travels on each [sized row](../app/mods/explorer/main.luau#L266), even when
there is no text to pick. A folder without size data or an unframed sidebar
has no width explanation. The semantic action and message stay unchanged.

| First usable argument | Input | Result |
| --- | --- | --- |
| Numeric prop | `prop` | Width compared with minimum |
| Boolean from parent | `band` | Use even a false result, omit width and comparison |
| Measured strip | `measured` | Compare the last sample, which Explorer caps at its minimum |
| None | `unknown` | Hide pending a width, omit width and comparison |

Widths and minima must be finite numbers from 0 to 100,000 points.
Invalid inputs fall through. Invalid minima or declarations fail the view.
The input channel is supplied by the author. The [runtime](../crates/moonframe-core/src/node/width.rs)
records which argument won and the actual result. It cannot prove where an
arbitrary argument originally came from, that other code respected the
decision, or what pixels were visible. A band carries no evidence about
the comparison its parent used.

The owner call site is `line`. For a declared constant, `minimum_line` is
a source hint from a bounded scan of the loaded module (up to 256 KiB).
It requires a unique line with the exact `local NAME = ` prefix and matching
literal value. This is a textual hint, with no parsing or edit authority.
No path, label, entry size, selected ID or source text is included in the
decision. A stale revision fails before inspection. A fabricated Luau
table cannot supply evidence.

The default is private. An authorized host must separately grant
`layout.<feature>` for the target and revision. Even local
`explain_row(..., true)` omits private decisions. Explorer explicitly
opts into public inspection with `public = true`. The
[toolbar test](../crates/moonframe-core/tests/explain_width.rs#L211)
uses a private width to choose a caption and requires `layout.caption`.
An ordinary guard grant named `caption` cannot expose it.

## Release cost on 17 December 2026

The [width_cost probe](../crates/moonframe-core/tests/explain_width.rs#L351)
uses a real mounted Explorer and 24 built, sized files. Each process warms
up for 30 iterations, then sends 300 alternating 238 and 239 point samples.
The redraw timer encloses the send with tracing off. The separate explanation
timer encloses one `explain_action` after querying the current revision.
Neither includes native drawing, provider I/O or presentation.

The two isolated builds used the same checkout based on `3315d225`, with
the pre-existing worktree changes. The baseline used the original Explorer,
prelude, declarations, node readers, explanation and pick report, excluding
the width recorder and capture budget field. Both used Cargo release thin
LTO, locked and offline, incremental compilation disabled. For a repeat,
build the same fixture and `width_cost` function in each revision with
`cargo test --release --locked --offline -p moonframe-core --test explain_width --no-run`.
The earlier tree only needs the shared fixture, not tests calling the new API.
Run each executable with `--ignored --exact width_cost --nocapture`.
Eight pairs alternate which executable runs first, starting with the baseline.
Each CSV has 2,400 samples per build in nanoseconds.

| [Repeat](../scripts/explorer/raw/vision-why/repeat.csv), µs | p50 | p95 | p99 |
| --- | ---: | ---: | ---: |
| Redraw before | 359.500 | 419.542 | 444.458 |
| Redraw after | 373.334 | 421.958 | 453.042 |
| Explain before | 14.250 | 16.292 | 19.250 |
| Explain after | 19.958 | 22.334 | 23.667 |

The table pools samples and uses nearest ranks. Taking the median of eight
within-pair differences of medians gives **+9.521 µs** for redraw and
**+5.541 µs** for explanation. The [first run](../scripts/explorer/raw/vision-why/width.csv)
during concurrent builds gave +9.312 and +7.573 µs, with redraw p99 of
2,752 and 4,919 µs. The repeat followed a tighter source hint check and
removal of a redundant accessor. The machine was shared throughout.
