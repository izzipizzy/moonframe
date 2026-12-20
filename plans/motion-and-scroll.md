# A missing click, a borrowed color and a faster frame

Three problems looked like the same list optimization. The host could
run out of Luau rows while scrolling, a reused slot could inherit another
thread's animation, and constructing every native row cost time even when
clipped. Each needs a different check. This round follows the
[current viewport experiment](current-bounds.md).

## What ships

The [Rune host](../crates/moonframe-rune/src/lib.rs#L627) asks for the next
window when fewer than three buffered rows remain on either side, capped
at the source boundaries. The poll sees the previous offset. Waiting for
an uncovered row left the last 116 points empty at offset 3,828, and the
host could go idle before repairing it. The [regression](../crates/moonframe-rune/src/tests/inbox.rs#L464)
failed on the original code at offset 3,836 with item 66 missing. It now
checks 80 wheel frames in both directions and verifies the dispatched
IDs at the exposed edges. The requested overscan stays at 16 per side.

The [longer replay](rune-scroll.md) lost eight of 28 clicks before the
change. All 28 now arrive exactly once. The median sum of 208 moving
frames grew from 24.6377 to 25.6899 ms across eight paired warm runs.
Two extra refills account for 78 extra native row builds. We accept this
cost to keep content and input available. A step larger than the reserve,
including accumulated wheel events, can still outrun it. A destination
outside the buffer needs a separate host solution.

Core also offers [List::transition_keys](../crates/moonframe-core/src/node/transition.rs#L49).
The [contract and tests](transition-identity.md) scope a root to its
mounted list, account for a changed action target, and reject ambiguous
siblings before clipping. Hosts opt in. No new Luau syntax is needed.
The existing painters still use their original motion paths.

## Does the shared key change what Rune paints?

We put the new core method into the previous two-inbox harness and changed
only how the adapter identifies rows. The shipped conversation component
uses explicit keys for ordinary rows and semantic actions for the virtual
inbox. The [fixture](../scripts/explorer/identity/rows.patch) requires the
single inbox.open action and canonical numeric thread IDs. It gives a
thread the same path in the eager and indexed row painter, refreshes the
indexed key version using the ordered keys and preserves owner boundaries.
This encoding is specific to the fixture. It cannot stand in for arbitrary
strings, duplicates, or anonymous rows.

| Replay | Frames to completion | Eager vs narrow | Stock indexed vs narrow |
| --- | ---: | ---: | ---: |
| Positional | 45 | 366 avatar fills | 20 background fills |
| Shared key | 39 | 0 differences | 20 background fills |

The [raw frame hashes](../scripts/explorer/identity/frames.csv) retain all six
runs. The observer compares draw order, rectangles, radii, fills, borders,
parameters, clips and fades, plus visible text and geometry. It excludes
atlas UVs. Each row in the table compares synchronized runs under one
policy. The positional controls reproduce the archived hashes exactly.
The keyed runs reached idle six simulated steps sooner, so comparing the
two policies by frame number after idle would misalign the final inputs.
Both completed the same focus, activation, selection and provider checks.
The stock background differences persist in frames 5–17. Identifying the
same item does not force it to start animating at the same time.

During continuous scroll the indexed path also exposed a second anchor
adjustment of 1,088 points. The [trace](../scripts/explorer/rune-scroll/anchor.txt)
explains why resetting the virtual stack when its origin changes is only
a diagnostic. It can destroy continuing state. The next Rune experiment
should let one layer own scroll anchoring and test a real color change
in a surviving, focused row. Leave upstream defaults alone.

## How much speed survives the safety checks?

The [GPUI experiment](gpui-safe.md) now reserves the whole buffered subtree
against the frame's draw limit, snapshots eligible rows and falls back for
unsupported lifecycle behavior. With 27 mounts the eager and deferred paths
both reported the same first over-budget node. Right update median fell
from 4.0280 to 2.3251 ms and left from 3.9796 to 2.2105 ms. Both include
prepaint. The next step is an immutable shared row source with a bounded
retention cost and accessibility checks. Neither experimental renderer is
enabled. These measurements cover instrumented headless workloads, not
display latency or a comparison with Finder.

The [reproduction instructions](../scripts/explorer/README.md#motion-and-continuous-scroll)
link the three host trials and their controls.
