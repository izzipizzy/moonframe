# Recovering a DevTools Source hint after typing

The [provider test](../crates/moonframe-providers/src/window_agent/tests/save.rs#L232)
runs one private JSON Lines session against the shipped DevTools mod.
It exercises [Save](save-action.md) while changing the shortcut hint.
The draft survives recovery and the file stays unchanged.

## Setup and authority

The [temporary shell](../crates/moonframe-providers/src/window_agent/tests/save.rs#L26)
is a disposable `main.luau` in a bundled app layer that keeps `devtools`.
The host selects Source, publishes a shell selection, checks the resulting
`Devtools::Read` and adds the file contents to its actual reply with
`with_fields`, preserving the request ticket. It then picks the **devtools**
owner for capture. The shell being edited and the owner
drawing the editor are different.

- `CaptureGrant { owner: DEVTOOLS, inputs: &[] }` suffices for this Source
  view. The selection and draft are private owner state. The trusted
  worker handles a snapshot of that state even with zero app inputs.
- `with_actions(ActionPermission::Read)` grants discovery, query and watch.
  `with_inspection()` permits redacted explanations. Invocation returns
  `unauthorized` even when Save is enabled.
- `with_edit(before, after, EditPermission::ApplyUndoAndRecover)` approves
  the full [DevTools module](../app/mods/devtools/main.luau) embedded at
  build time and the same bytes with exactly one substitution.
  **saves, and the window reloads** becomes **saves and reloads this window**.
  Both sources stay with the host. This grants no general source editing,
  presentation changes or file access to the client.

## Finding Save without a target

The [client](../crates/moonframe-providers/src/window_agent/tests/save.rs#L167)
checks `describe.requests` for `{"method":"actions"}`, then sends that
request without an owner. It considers disabled, supported, unambiguous
items in the returned catalog. For each candidate it queries the returned
owner, action and ID, checks the snapshot against the catalog and explains
the query revision. A live client should rediscover if the draw changed.

Exactly one candidate declares both `write` and `reload`. The test checks
the discovered identifiers against the expected Save control only after
selection. It uses the returned identifiers for the rest of the session.
This identifies Save in this fixture. If several candidates match, the
client needs more evidence before choosing one.

## What the session verifies

Two anonymous pipes carry requests and replies through `AgentClient::serve`.
The host runs `drain_live` on wakeups. Every decoded reply is checked for
fixture text, source fragments, paths and both hints.

| Step | Ticket or target | Result |
| --- | --- | --- |
| Discover and subscribe | `devtools.save`, ID `source` | Save is disabled. Explanation reports `clean` and possible effects `write` and `reload`. |
| Preview | Original capture revision | The first wake submits baseline replay to the [stream worker](window-worker.md). The second stages one changed text. The live hint stays original. |
| Apply | Preview ticket | The reviewed hint appears. Save stays clean and the watch reports no change. |
| Type | Host routes `ViewAct::Fill` through the real textbox change handler | Save becomes enabled. Explanation reports `dirty`. The watch returns the new snapshot once. |
| Undo | Apply revision | `stale` protects the later draw. |
| Preview recovery | Same apply revision | The original source is staged against the new state. The reviewed hint and draft remain live. |
| Recover | Fresh recovery ticket | The original hint returns. Save stays dirty. The editor value and `source.text` contain the draft, while `source.loaded` retains the original. |
| Release and close | Original capture revision, then EOF | The draft remains. No save request was issued and the temporary file is unchanged. |

The client calls `verify` with the original capture revision. It reports
a match during preview and a difference after apply. After recovery the
catalog and query agree on the new revision. The original capture still
differs because the draft changed. The host separately checks the built
hint, textbox and private state. No source text crosses the connection.

Recovery preview still runs synchronously. Typing here exercises the
workspace field binding. Native keyboard delivery, focus, presentation,
writes and reloads require separate host checks. No core change or new
wire method was needed for this session.

Run the focused test with

```sh
cargo test --locked -p moonframe-providers --lib -- window_agent::tests::save::
```
