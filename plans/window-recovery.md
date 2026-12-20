# Recover an edit after new input

Suppose you change a draft label, then select another conversation.
[Strict undo](window-transaction.md) refuses to restore the VM holding
the previous selection. Keep the original `EditUndo` if you want to offer
an explicit recovery. The [recovery preview](../crates/moonframe-core/src/workspace/capture/edit/recovery.rs)
runs the old source with the latest selection.

```rust
// After a later owner draw, on an explicit request from the host.
let mut recovery = undo.preview_recovery(ws, grant)?;
// Inspect recovery.view() privately. After separate approval:
let recovered = recovery.apply(ws, grant)?;
```

While the installed draw is current, use `undo.undo(ws, grant)`. Recovery
requires a newer draw on the same mount, with the installed source and
load generation intact. A reload of identical bytes, another swap, a
remount or a spent undo handle disqualifies the request. The original
source comes from the displaced VM. No files are read or written.

The preview captures the current state, props, authorized inputs and list
windows. It replays the current draw and stages the old source in a fresh
VM under the original text or presentation permissions. The usual checks
reject new or missing reads, initializer sends, state migration and
disallowed tree changes. A zero-change preview is valid here. For example,
the edited draft may be offscreen, and its label should still revert when
it comes back into view.

If input races the apply, discard the stale preview. The original handle
can preview again if the same edit is still installed. Request a redraw
after a successful apply. The returned handle can strictly undo that swap
while its revision is current. Recovery never runs automatically.

Only serialized data carries across to the fresh VM. Locals, closures and
table identity can change. Review the full source because validation covers
only the captured draw. Preview runs synchronously and leaves the live
owner and the original handle untouched.

Run the [focused workspace tests](../crates/moonframe-core/src/workspace/capture/edit/recovery/tests.rs)
with `cargo test --locked -p moonframe-core --lib workspace::capture::edit::recovery::tests`.
