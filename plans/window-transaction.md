# Edit one live Luau mod in memory

A trusted host supplies two complete source strings for one picked owner.
Keep both strings, the capture and both handles in the host. Authorize
preview and apply separately from capture. The [window session](window-agent.md)
owns client permissions, tokens, redraws and cleanup.

```rust
let mut preview = capture.preview_edit(ws, grant, before, after)?;
// Only the trusted host can see the private checked tree.
let staged_view = preview.view();
let count = preview.changed_texts();
// After separate approval, while the picked draw is current
let mut undo = preview.apply(ws, grant)?;
let applied_revision = undo.revision().to_owned();
// Only while that installed draw is current
let restored_revision = undo.undo(ws, grant)?;
```

## What preview checks

The [transaction](../crates/moonframe-core/src/workspace/capture/edit.rs)
checks the exact loaded source bytes, original mount, authorized reads,
current draw, list windows and serialized state and props. It never consults
the source file. It requires a successful [baseline replay](capture-replay.md)
of the captured tree and reads. Stateful component definitions in the
shared library cannot be replaced. Mods that use those components can.

The candidate runs in a separate silent Luau VM with the captured library,
stylesheet, list windows and app slices. Its reload initializer receives
copies of state and props and `restored = false`. A send, failed migration,
changed data after init or drawing, broken child or new read fails preview.
Module declarations, including subscriptions, keys, paste messages, menus,
metadata and the presence of init and update, must agree. The layered rules
must match. Source and checked tree each have the capture's 4 MiB budget.
Compilation and drawing run synchronously under the usual VM limits.

By default at least one drawn text string must change. Text can be at the root or
inside rows, columns and list rows. The entire checked tree must otherwise
match, including source lines, semantic IDs, hidden messages, input values,
styles and mount props. Keep UI calls on their original lines. An edit to
an unbuilt row alone has no visible change to validate.

## Apply and undo

Each operation rechecks authority, mount, revision, loaded source, data and
list windows before swapping the VM and its checked view together. The
original VM retains its locals and row closures. No initializer runs again.
The slot keeps its input stamp and gains a fresh revision on each swap.
The host should request a redraw after either successful swap.

Each handle succeeds once. An intervening owner draw, reload or remount
invalidates the operation even if the visible text comes back. Dropping
a preview discards it. Dropping undo releases the original VM and leaves
the edited mod live. If undo is stale, preserve the newer work. A normal
file reload still loads the on-disk source. The transaction itself never
saves state, routes sends or writes files.

**Trust the entire candidate.** This checks one draw. Later updates,
unbuilt rows, future reads and effects can differ. Only plain data crosses
into the replacement VM. Locals and table identity can change. The staged
VM keeps Luau logging and peak reporting disabled after apply. The ordinary
in-process bytecode cache can retain source after handles are dropped.

[Focused tests](../crates/moonframe-core/src/workspace/capture/edit/tests.rs)
exercise a mounted mod with input, props and scrolled rows. They delete the
fixture before preview, check that undo restores a captured local on the next
update, and exercise scoped row refresh and full redraw after apply.

```sh
cargo test --locked -p moonframe-core --lib workspace::capture::edit::tests
```

For a new draw on the same loaded module, a host can offer an explicit
[recovery preview](window-recovery.md). The [presentation option](window-presentation.md)
also permits spacing and text styling within a reviewed pair of sources.
