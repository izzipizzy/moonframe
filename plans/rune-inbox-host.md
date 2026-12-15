# Which Rune frame painted each inbox?

December 14, 2026, starting at `350b4fab` with the concurrent provider changes.

The [headless test](../crates/moonframe-rune/src/tests/inbox.rs#L256)
mounts two Luau owners in one 800 × 600 Rune runtime at 1×. Both use
`conversation-list`, list ID `threads`, action `inbox.open` and the same
conversation IDs. Two [Latest workers](../crates/moonframe-rune/src/tests/inbox/feed.rs#L59)
start at 100,000 virtual rows each. The driver waits for both revision 2
publications, requests left 3 and holds it until Rune polls the mailboxes.
The stale left result never entered the traced draws or the paint records.

| First headless paint in headless-main | Owner | Request | Generation | Native offset in points |
| ---: | --- | ---: | ---: | ---: |
| 1 | left | 1 | 1 | 0 |
| 1 | right | 1 | 1 | 0 |
| 16 | right | 2 | 2 | 3,200,279 |
| 17 | left | 3 | 3 | 3,200,075 |

The driver counts calls to `Runtime::frame` from one. It uses Rune's real
poll and key handlers. A native instant scroll sets each starting offset,
then the next poll refills the distant rows. Clicking a row and pressing
Down in that owner's search field saves a cursor. A second click selects
another conversation. Right keeps keyboard focus throughout both wins.
Up recalls the right cursor, then a click transfers focus and Up recalls
the left one. Four pending click effects retain their senders, destinations,
values and order. No effect runs. The idle poll after each win requests
no frame work. This checks the host poll, not OS wakeups or caret blinking.

## Two failures

After the first refill the left scroll handle read 3,200,011, yet the
label for thread 50002 was at y = −3,043,859.5. Rune interpolated recycled
rows from the old window. A [local instant layout](../crates/moonframe-rune/src/render/containers.rs#L488)
when the window moves or the virtual count changes puts that label at
y = 155 on the refill frame. Animating a replacement also left eight
glyphs inside a preview that had already changed to ten.

Right then stayed at 3,200,151 after two prepends. The [adapter](../crates/moonframe-rune/src/list_anchor.rs)
now saves the top semantic action before applying a latest-only virtual
list batch in the main window. It moves the native handle in the same
poll only when a unique match shifts by the count increase in the built
rows. Left keeps thread 50000 plus 11 points, right 50002 plus 23.
All clipped name rectangles remain unchanged in the 384-point viewports.
The [fallback test](../crates/moonframe-rune/src/tests/inbox.rs#L411)
covers the top, append, duplicate IDs and an anchor beyond the built rows.
This is bounded to fixed heights and direct virtual list publications.
Explicit scroll requests and bottom following take precedence.

## Evidence boundary

The [observer](../crates/moonframe-rune/src/tests/inbox.rs#L192) reads
the completed CPU scene. Avatar colors interpolate, so the fixture uses
different lengths of synthetic preview text instead. For each fully
visible preview it counts nontransparent glyph centers inside both the
text rectangle and the paint clip, checks the pane and compares the marker
with the slot's traced build input. The two worker identities stay distinct.
Direct worker triggers have no dispatch ID. The trace prints metadata only.

The [optional platform hook](../crates/moonframe-rune/src/launch.rs#L337)
reports main-window submission on Drawn with Rune's own zero-based report
sequence, which also counts skipped and unchanged reports. It has no proof
of row contents. Neither observer schedules a frame. No platform window,
GPU submission, display presentation or timing was measured here.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo test --locked -p moonframe-rune --lib tests::inbox -- --nocapture
```
