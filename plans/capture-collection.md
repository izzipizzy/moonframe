# Capturing one live owner

A trusted developer host chooses the exact owner and the names of the
inputs it is willing to retain. Never copy a client's request into a
grant. A read or operate scope alone does not authorize capture.

```rust
let grant = CaptureGrant { owner: "explorer#files", inputs: &["files"] };
let revision = ws.component_revision(grant.owner, grant)?;
let capture = ws.capture_component(grant.owner, &revision, grant)?;
let matches = capture.replay()?.matches;
```

If the host has already queried `view_actions`, it can pass that
catalog's revision directly. Keep the original revision when the user
chooses an owner. Replacing it with a fresh one would silently accept an
intervening change. `component_revision` avoids traversing the action
tree, so long labels or a truncated catalog do not prevent inspection.
It checks access and draw freshness. Only capture checks whether the
private values can be represented and fit.

## What the grant covers

The [collector](../crates/moonframe-core/src/workspace/capture/collect.rs)
retains one owner's plain state, props, requested list windows, loaded
program, scoped library, stylesheet, strictness and checked node tree.
The tree can contain labels, paths, messages and props passed to children.
A mount remains a reference. Capturing its target requires its own grant.
A grant for `explorer` never reaches `explorer#files` or a sibling.

The input boundary is the top-level key of `app`. Granting `files` allows
the **whole value**, even if a row used only one field. The grant also
covers private data already in the owner's state, props and output,
including data that arrived in earlier messages. There is no field-level
redaction or provenance tracking inside those values.

- Only `dark`, `modifiers`, `window` and `zoom` are implicit. Even built-ins
  such as `kinds` can contain another module's tab props.
- Each remaining observed key requires a literal grant, including an
  absent key. Absence stays in the read set and has no entry in the
  captured map. Iterating all of `app` is unsupported.
- Values come from the module's last view or scoped list refresh. This
  preserves an inherited window override. Unread values stay out, even
  when granted. A virtual list anywhere under a captured key fails the
  capture without fetching rows.
- No workspace reload, filesystem access, redraw, update or effect
  delivery occurs. Captures keep the in-memory library alive. Release
  them promptly. Treat [replay output](capture-replay.md) as private.

## Freshness and bounds

A remount changes the slot identity. A new load or draw changes its
revision. A sleeping pane may retain the same token through an update or
provider change, so both methods also check the draw cache's invalidation
rules. Capture compares VM props with the mounted props and refuses
drift. Failed loads, updates, views, broken children, stylesheet errors
and failed inputs prevent capture. Errors carry no diagnostic payload.

The plain state is read from the current VM using the existing bounded
reader. A view that mutates its own state can leave a different value
from the one it began with. Replay can expose divergence, but a match
does not reconstruct earlier mutations or establish purity.

| Resource | Limit |
| --- | --- |
| Owner | 1,024 bytes |
| Input grant and observed keys | 64 each, 256 bytes per name |
| Requested list windows | 256, with IDs up to 256 bytes |
| State, props and granted reads together | 4 MiB of values, keys and strings, depth 16 |
| Mod source | 4 MiB |
| Checked tree preflight | 4 MiB of streamed debug text |

The tree check counts formatted bytes in a sink before cloning, including
repeated strings and nested messages. It stores and logs no text. The
limits bound work approximately. Allocator overhead, shared source
libraries and VM memory have separate costs. Capture runs synchronously
on demand and should stay out of frame rendering.

[Focused tests](../crates/moonframe-core/src/workspace/capture/collect/tests.rs)
exercise live Luau modules, a mounted list, a stateful component in a
miniapp, deleted source files, unused provider lifetime, preserved effect
queues, sleeping owners, remounts and size limits. Run
`cargo test --locked -p moonframe-core --lib workspace::capture::collect`.
