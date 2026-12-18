# GPUI guard visibility with two Synchronize buttons

16 December 2026. The [headless GPUI test](../crates/moonframe/src/e2e/guard_visibility.rs)
uses the same [Luau source](../crates/moonframe-core/fixtures/guard-visibility.luau)
as the [Rune test](guard-visibility.md), in a 480 × 240 window at 1×.
**GPUI now matches Rune** on the full 160-point width, the 82-point clip,
the two pointer locations and stale guard rejection.

The [earlier GPUI run](../scripts/explorer/raw/live/guard-visibility-gpui.json#L46)
allocated 101 × 28 points in both guard states. GPUI left sizing to the
component even with an explicit width. The [renderer](../crates/moonframe/src/render/elements.rs#L654)
now applies each supplied dimension after compact sizing, scales it with
page zoom and prevents flex shrink. Omitted dimensions keep their defaults.
The guard test asserts 160 points in both states. A second test clicks
near the enlarged lower-right corner of a compact button, verifies a change
from 160 × 44 to 240 × 66 at 150% zoom, then clicks there to restore 100%.

| [GPUI record](../scripts/explorer/raw/live/guard-visibility-gpui-sized.json) | Guard revision | Granted online | Guarded Click advertised | Full / visible width |
| --- | --- | --- | --- | --- |
| [Blocked, frame 5](../scripts/explorer/raw/live/guard-visibility-gpui-sized.json#L8) | `13a02bdb68fba4cd` | false | No | 160 / 82 |
| [Ready, frame 16](../scripts/explorer/raw/live/guard-visibility-gpui-sized.json#L170) | `ba593043de211823` | true | Yes | 160 / 82 |

**The stale interval.** Within one GPUI window update the test sent
`connect` to Luau. Before requesting another frame, the workspace had the
new enabled revision while the [last accessibility tree](../scripts/explorer/raw/live/guard-visibility-gpui-sized.json#L147)
still lacked Click for this button. The old revision returned `stale` from
`explain_action` even with permission to read `online`. The frame field is
the [inspector recording counter](../crates/moonframe/src/inspect.rs#L232).
It stood at 11 during the gap and does not count every display refresh.

## What the test joins

- [One immutable read](../crates/moonframe/src/e2e/guard_visibility.rs#L115)
  takes the unique renderer stamp for `shell / sync / project`, the guard,
  the button and parent bounds, the GPUI quad masks and the accessibility
  tree. The guard argument was omitted without an input grant. Granting
  `online` returned the boolean supplied to the callback at line 1 with
  the drawn revision. A subsequent [real inspector click](../crates/moonframe/src/e2e/guard_visibility.rs#L193)
  independently confirmed that owner, action, ID and revision on both draws.
- Both buttons were named Synchronize. The [debug tree check](../crates/moonframe/src/e2e/guard_visibility.rs#L40)
  matched the guarded path `shell/1/0` by GPUI element ID. Its AccessKit ID
  stayed the same across the change. The other button at `shell/0` had a
  distinct ID and advertised Click throughout.
- In logical x, y, width, height order, the full button was
  `[0, 36, 160, 28]` inside the row `[0, 36, 82, 32]`. The intersection,
  the inspector’s visible rectangle and the [bounding box of masked paint quads](../scripts/explorer/raw/live/guard-visibility-gpui-sized.json#L117)
  all gave `[0, 36, 82, 28]`. The outside click lands halfway between
  the clip and the button’s right edge. It moved from x = 91.5 in the
  baseline to x = 121 after sizing.
- With picking and the selection card off, GPUI received pointer clicks at
  `(121, 50)`, inside the full bounds beyond the clip, then `(20.5, 50)`
  inside the visible area. [Luau receipt counts](../scripts/explorer/raw/live/guard-visibility-gpui-sized.json#L307)
  stayed zero for both blocked clicks and the clipped enabled click. Only
  the visible enabled click delivered, exactly once. The other button or
  a misrouted disabled message would add 100.

This measures test-window layout, quad masks and pointer routing. The
GPUI debug tree exposes action flags but omits the disabled bit and node
bounds. The test does not dispatch an accessibility action, inspect glyph
coverage, measure displayed pixels or exercise an OS accessibility client.

## Frame check

On the same machine, the [existing benchmark](../crates/moonframe/src/e2e/click_held_bench.rs)
drew 500 rows with 500 compact buttons without explicit dimensions.
After five warmups, each process measured the median of 200 forced draws.
In [run order](../scripts/explorer/raw/live/guard-gpui-frames.txt) these
were 29.601 ms before, 28.757 ms after, 22.329 ms after
and 35.845 ms before. These were unoptimized debug builds with concurrent
work on the machine. The spread precludes a speed claim. This checks the
default path only.

## Reproduction

Eight tests passed together. An isolated replay of the two guard visibility
tests matched the geometry, masks, accessibility identities and click results. Opaque
revisions can differ. The saved JSON is the combined run’s single
`GUARD_VISIBILITY` record, indented.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
out=$(mktemp -d)
rail() { /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- timeout 270 "${@:2}"; }
rail guard-gpui cargo test --locked --offline -p moonframe --lib --no-default-features \
  --features markdown,alacritty,docs,messaging,studio -- e2e::guard_visibility:: \
  e2e::zoom:: e2e::tab_actions:: e2e::view_access::a_named_click_follows_its_control_after_a_layout_change \
  --test-threads=1 --nocapture > "$out/run.log"
rail guard-data python3 -I - "$out/run.log" "$out/draw.json" <<'PY'
from pathlib import Path
import json, sys
log = Path(sys.argv[1]).read_text()
assert "test result: ok." in log
draw, = [json.loads(line.split("GUARD_VISIBILITY ", 1)[1])
         for line in log.splitlines() if "GUARD_VISIBILITY " in line]
with Path(sys.argv[2]).open("x") as output:
    json.dump(draw, output, indent=2)
    output.write("\n")
PY
rail guard-frames cargo test --locked --offline -p moonframe --lib --no-default-features \
  --features markdown,alacritty,docs,messaging,studio -- e2e::click_held_bench:: \
  --ignored --nocapture --test-threads=1
```
