# Which list item owns the color in flight?

A jump can put a different row at every offset in the built buffer. A
prepend can do the same at every absolute index without changing the
window at all. [Rune](../crates/moonframe-rune/src/render/containers.rs#L508)
currently passes the buffer through [numbered children](../crates/moonframe-rune/src/render.rs#L377).
[GPUI](../crates/moonframe/src/render/list/leaving.rs#L35) uses explicit
keys where present and absolute indices otherwise. Both positional paths
can give a new item its predecessor's color.

## Core contract

Call [List::transition_keys](../crates/moonframe-core/src/node/transition.rs)
once per built window and zip with `list.rows` before selecting native rows.
The iterator borrows the checked tree. It scans the buffer for duplicates
and looks up each requested identity in a temporary hash table. Work and
space are bounded by the built rows and their key bytes. No Luau runs,
strings are borrowed, and neither production host calls it yet.

- A root stack's explicit key must be unique. Its optional semantic
  action and ID also participate in equality. Rebinding a fixed key
  starts fresh even when the [scroll anchor](../crates/moonframe-core/src/node/list_scroll.rs)
  stays the same.
- Without a key, use the root's exact action and ID if unique among
  unkeyed roots. A child's action cannot name its parent. The two kinds
  of key are distinct. All copies of a duplicate sibling key yield
  `None`, even when clipping hides the other copy.
- `None` means no inherited motion anywhere under this row. Never use
  `None` itself as a shared map key. Only built siblings can be checked.
  Authors must keep IDs stable and unique across the logical list. Core
  cannot detect an ID silently recycled for unrelated data.

## Executable reference

The [Luau tests](../crates/moonframe-core/src/tests/transition_identity.rs)
run the same three-row buffer with explicit keys and with semantic actions
alone. Each avatar and badge has the same child key across rows. They
swap places on prepend. The table gives the avatar's accent alpha halfway
through a linear 100 ms transition. The badge takes the complementary
alpha. Each step starts from the previous settled tree. An entering item
takes its target immediately.

| Change | Built IDs | Avatar alpha at 50 ms | Field requesting focus |
| --- | --- | --- | --- |
| Jump from a b c | d e f | .75 .75 .25 | edit-e at position 5 |
| Prepend x | c d e | .25 .50 .75 | edit-e at position 6 |
| Reorder | e c d | .50 .50 .25 | edit-e at position 4 |
| Delete e | c d f | .75 .25 .75 | none |

Reusing buffer slot zero would give d .50 on the jump. Reusing absolute
index three would give c .50 on prepend. The test computes the reference
from real resolved backgrounds and matching row and child keys. It checks
row and avatar click payloads and Enter on every current field, including
the updated position. The old avatar for b fails after the jump. Both
actions for e fail after deletion. The returning f has no cold history.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked -p moonframe-core --lib tests::transition_identity
```

## Host obligations

1. Scope the typed key to a window, drawing instance and list mount.
   Preserve component boundaries if encoding a string path. Propagate
   the root through the native row and all descendants. Append local
   keys for movable children and use slots only for fixed roles. Reset
   on incompatible widget replacement. Invalidate cached key order even
   when buffer start and length stay fixed.
2. Keep history only for continuing mounts. Retire absent and ambiguous
   paths, including children. Isolate any exit drawing from live state,
   focus and input. A buffer eviction alone cannot establish deletion.
3. Reacquire fields by owner and stable field ID. A positional view
   reference can address another field after reorder. Resolve current
   actions independently of motion. [Buffered actions](viewport-validity.md)
   can remain valid outside the clip.
4. Verify intermediate native paint, interruption, focus transfer and
   release, clipped pointer hits and idle behavior on each renderer.
   The reference samples styles and declared focus. It cannot establish
   what a compositor drew or which native field has focus. Different
   mount times can still change animation onset even with correct keys.
