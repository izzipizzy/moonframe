# Which rows and actions belong to this viewport?

The [growth counterexample](native-panes.md) lost content on the first
larger frame. These [three core tests](../crates/moonframe-core/src/tests/viewport.rs)
supply expected geometry, identities and actions for changes like that
one. They complement the [provider and style checks](incremental-validity.md).
Run them from the repository root with

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked -p moonframe-core --lib tests::viewport
```

## Geometry independent of the built window

The reference walks the source heights starting at top padding minus
scroll. It records a row only when its intersection with the viewport
has positive height. A row touching just the bottom edge is outside.
`RowHeights::shown` may supply extra candidates. Clipping those candidates
using their reported tops and heights must give exactly the reference
indices. The first and last quarter-point samples of each intersection
must map back to the same row through `at`.

The sweep uses empty, uniform and variable lists, top padding of 0 or
7.25 points, five viewport heights from 0.25 to 128 and scroll offsets
from 0 to 105 in quarter-point steps. These fractions are exact in binary.
For every nonempty case, the reference finds the nearest scroll offset
that fits each requested row in full. A row taller than the viewport
aligns to the top. This checks `ListScroll::Row` before host clamping.

## One inbox, two independent workspaces

Both load the shipped [conversation list](../app/components/conversation-list.luau)
with 24 identically named conversations, IDs 0 through 23. The control
builds all rows with reuse disabled and never receives a window request.
The other enables reuse and requests eight rows starting at index 2.
Each observation compares the entire built slice with the control and
checks the visible IDs separately. The test reads each change immediately,
without an extra refresh.

| Change | Pane height | Visible IDs in order | Expected input and appearance |
| --- | ---: | --- | --- |
| Scroll to 129.5 points | 128 | 2, 3, 4 | Only 1.5 points of 4 show. Its click sends `pick`. |
| Select 4 and expand within the same 860 × 384 window | 320 | 2 through 7 | Only 4 resolves to the accent background. |
| Resize to 500 × 512 | 448 | 2 through 9 | Search requests focus. The same IDs now send `preview`. |
| Remove 4 | 448 | 2, 3, 5 through 10 | The anchor for 5 moves to index 4. The old reference for 4 rejects clicks and Enter. |
| Reveal the last row | 448 | 17 through 23 | The window stops at the end. The anchor and click for 5 are gone. |

Both list window changes leave the full view count unchanged. At every
step Enter addressed to the field returns its `find` submission. Enter
addressed to a visible conversation uses the owner's `open` binding.
The list exposes semantic anchors. A separate Workspace test uses explicit
keys and unequal heights. At a fixed offset with seven points of padding,
row b ends at screen y = 14. Exactly there a click resolves to c at
position 3. Removing the 48-point c puts d at position 3 with a new
payload and exposes two points of e.

## What a host still has to check

Core can resolve a semantic action anywhere in the built window, even
outside the clip. The tests supply the scroll offset and inspect the
declared pane height, focus request, key routing and resolved style.
A native probe must still check actual layout, clipped pointer targets,
platform focus, animated exits and paint on the first changed frame.
