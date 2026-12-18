# One Rune draw with a named guard, clipping and accessibility

16 December 2026, based on `3315d225`. The [headless test](../crates/moonframe-rune/src/tests/guard_visibility.rs#L287)
draws two buttons called Synchronize. Only one binds the Luau action
`shell / sync / project`. Its enclosing row clips the right side. A change
to the `online` argument enables it without changing its key or layout.

## What the test measured

Each row below describes one frame. The frame number counts calls to
`Runtime::frame` in this test window. Commits come from Rune's frame stats.
The owner revision binds the permitted guard read to the drawn target.
Coordinates are logical points in a 480 × 240 window at 1×.

| [Run record](../scripts/explorer/raw/live/guard-visibility-rune.json) | Rune commits | Owner revision | Guard argument | AccessKit Button | Full / clipped width |
| --- | ---: | --- | --- | --- | --- |
| [Frame 61](../scripts/explorer/raw/live/guard-visibility-rune.json#L9) | 3 | `f6060357df1dc24e` | online = false | disabled, no Click | 160 / 82 |
| [Frame 182](../scripts/explorer/raw/live/guard-visibility-rune.json#L327) | 8 | `fc160ff8daf76067` | online = true | enabled, Click | 160 / 82 |

**The stale interval matters.** After [frame 121](../scripts/explorer/raw/live/guard-visibility-rune.json#L319)
the test delivered `connect` to Luau through a runtime update, then read
before advancing Rune. The workspace already reported enabled at the new
revision. The same AccessKit key still reported disabled. The old stamp
returned `stale` from `explain_action`. Looking up the latest guard by
key alone could have attached the wrong value to that tree.

## How the observations join

* The test arms the existing action picker for the exact shell and sends
  pointer down and up through Rune. The [renderer](../crates/moonframe-rune/src/render.rs#L391)
  records owner, semantic pair and revision while building the inspected
  button. The [test](../crates/moonframe-rune/src/tests/guard_visibility.rs#L133)
  reads that unique record, the workspace, layout, paint instances and
  AccessKit tree through one immutable runtime reference before another
  frame can run. The element key `shell>shell/1/0` must match exactly one
  layout element and one AccessKit author ID. The duplicate accessible
  name makes label matching ambiguous. The completed pick independently
  confirms the action and revision.
* The test separately grants the exact input `online` for this target.
  Both draws report the actual boolean supplied to the callback at line
  1 of the [shared fixture](../crates/moonframe-core/fixtures/guard-visibility.luau). Without the grant, the same read omits
  the argument and lists `availability_inputs` as unknown. Other inputs,
  allocated bounds and presentation remain unknown in the semantic report.
* Both layout and AccessKit report `[0, 36, 160, 28]` in x, y, width,
  height order. Rune's ancestor-clipped rectangle is `[0, 36, 82, 28]`,
  checked against the measured parent. The inside point `(20.5, 50)`
  hit the button. Rune rejected `(121, 50)` inside its full bounds but
  beyond the clip. Rune retained an exiting inspector layer on release.
  The test checks the actual top hit as well as the layer's exit state.
* The [paint check](../crates/moonframe-rune/src/tests/guard_visibility.rs#L241)
  intersects glyph clips with enclosing layer clips for the isolated row.
  With opacity 0.5, the disabled group carried the clip on its outer
  layer. With opacity 1, the enabled glyphs carried it directly. Both
  gave edges `[0, 36, 82, 68]` in left, top, right, bottom order. Five
  glyph centers lay inside in each case, from eleven and six submitted
  glyphs respectively. Font-dependent counts are observations. A center
  test does not measure partial glyph coverage.
* After the inspector resolved at the same owner revision, Rune refused
  the disabled accessibility action with zero deliveries. The enabled
  accessibility action went through the real handler and Luau displayed
  one receipt. These [follow-up actions](../scripts/explorer/raw/live/guard-visibility-rune.json#L493)
  ran separately from the immutable measurements.

This is one headless Rune path using the pinned renderer and real Luau
workspace. The clip check assumes this fixture's untransformed rectangular
parent, nonoverlapping text and 1× scale. It establishes renderer geometry,
hit testing and generated AccessKit data. Physical presentation, final
pixel coverage, the OS accessibility tree, screen-reader behavior and IME
behavior remain unmeasured. See the [matched GPUI run](guard-visibility-gpui.md)
for the other renderer. No production APIs changed.

## Reproduction

From the repository root, use a fresh output directory. The measured run
passed the new test and four neighboring tests. A separate replay of the
new test produced the same geometry, action flags and clip counts with
fresh opaque revisions. The JSON is the test's single record, indented
for inspection. The original combined log is local to this run.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
out=$(mktemp -d)
rail() { /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- timeout 270 "${@:2}"; }
rail bounds-rune cargo test --locked --offline -p moonframe-rune --lib -- tests::guard_visibility:: tests::button_access:: tests::tab_actions:: --test-threads=1 --nocapture > "$out/run.log"
rail bounds-data python3 -I - "$out/run.log" "$out/draw.json" <<'PY'
from pathlib import Path
import json, sys
log = Path(sys.argv[1]).read_text()
assert "test result: ok." in log
draw, = [json.loads(line.split("GUARD_VISIBILITY ", 1)[1])
         for line in log.splitlines() if "GUARD_VISIBILITY " in line]
old, gap, new = (draw[k] for k in ["blocked", "before_renderer_commit", "ready"])
assert old["frame"] < gap["frame"] < new["frame"]
assert old["revision"] == gap["recorded"] != gap["current"] == new["revision"]
assert gap["result"] == "stale"
with Path(sys.argv[2]).open("x") as output:
    json.dump(draw, output, indent=2)
    output.write("\n")
PY
rail bounds-lint cargo clippy --locked --offline -p moonframe-rune --lib --tests --no-deps -- -D warnings
rail bounds-fmt cargo +nightly-2026-06-20 fmt -p moonframe-rune -- --check
rail bounds-sorted just check-sorted
rail bounds-size just check-file-size
```
