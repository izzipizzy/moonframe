# When can a pane keep its rows?

The [row transfer](row-transfer.md) proof covers a checked subtree in a
particular owner. A native pane also has a viewport, input targets and
resolved styles. The tests below compare those inputs to native rendering
with full owner builds at the same position. They exercise the shared
workspace offline, before the [GPUI and Rune frame probes](frame-work.md).

## Reproduce

From the repository root, in the dev test profile, run

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p moonframe-docs --example inbox --example third incremental_
```

The reference runs in its own workspace without row reuse. It receives
an extra cursor update or page delivery after each scroll to force a full
owner evaluation. Both tests check that this actually runs a view. Merely
scrolling two workspaces would exercise the same retained splice twice.
The comparison uses typed nodes, including actions and source locations.
The fixtures also check expected identities and outgoing messages directly.

## Three ways a cache can be wrong

* **Same owner, revision and view count, different targets.** The
  [inbox test](../crates/moonframe-docs/examples/inbox/tests.rs) mounts
  two real conversation lists with identical IDs from separate 100,000-row
  feeds. Each starts with thread 4 selected and the cursor on 2. Moving
  the left cursor to 6 runs one view and preserves the first row's child
  allocation. The left 64-row window then moves from start 0 to 1, 128
  and back to 0. No full view runs and the provider revision stays fixed.
  An identical window request does nothing. At 128 the cursor action must
  fail even though the right pane still contains thread 6. Back at 0 it
  must open thread 6 once on the left and leave thread 4 selected on the
  right. A cached hit target surviving eviction would dispatch too early.
* **Equal built rows, different future rows.** The
  [Commonplace tests](../crates/moonframe-docs/examples/third/incremental.rs)
  use the real Library with the [experimental wrapper](../crates/moonframe-docs/examples/third/reuse.luau)
  in one temporary copy. While rows 128 through 191 are built, change
  the second excerpt and rotate the first 64 notes left by one. The
  built list stays equal. Scrolling back must show the new excerpt at
  index 0 and the selection at 63. Clicking index 0 must select the new
  occupant and request both its note and its context. Keeping the old
  callback on equal output loses the edit and routes the click incorrectly.
* **Equal typed row, different paint.** Change only the selected note
  background rule in both temporary stylesheets. Reload, compare the
  Library's renewed watches and supply the same 200 notes. The selected
  row compares equal across reload, yet resolving its column with the
  current sheet and owner rules changes the background token from
  `list-active` to `danger`. A cache of resolved colors needs a style
  invalidation even when every node compares equal.

## Contract for a native experiment

Run each transition with reuse enabled and with construction forced.
Compare current owner and list, built range, visible identities, bounds
and clipping, selection and focus, resolved appearance and routed effects.
Keep the latest builder even when reusing today's visible content.
Invalidate hit targets as rows leave and test the same IDs in a sibling.
Repeat with a resize and a style change. A dependency that cannot be
validated should force construction.

These tests cover a logical cursor and requested list windows. They do
not exercise platform focus, pixel geometry, native event handling or GPU
output. The Library uses one synthetic page and no editor replies. Its
wrapper only caches the first 64 notes. No timing or native cache hit
rate follows from these assertions.
