# Explaining DevTools Save

Open the Source tab after picking an element with a file. The owner is
`devtools`, the action is `devtools.save` and the ID is `source`. The target
names the editor within that owner. It stays the same when the file changes.
When the button isn't built, the action is absent.

[Save](../app/mods/devtools/main.luau#L44) declares one availability function.
The [button and editor shortcut](../app/mods/devtools/main.luau#L380) use the
same frozen target. The [handler](../app/mods/devtools/main.luau#L672)
checks availability again against the current source. It ignores the extra
editor value a shortcut may carry and saves from the owner's state.
The legacy `"save"` message still runs the same guard.

| Source state in evaluation order | Enabled | Declared reason |
| --- | --- | --- |
| No text yet | No | `no_text` |
| Save awaiting a reply, even after another edit | No | `saving` |
| Text matches the loaded version | No | `clean` |
| Unsaved changes | Yes | `dirty` |

Only one save can be outstanding for that source. A successful reply
advances the baseline to the submitted text. If the user typed more,
Save becomes available again. A failure clears the outstanding request
and leaves the edits available for retry.

## Reading the result

Query or subscribe to the public target for the disabled bit. Typing in a
clean file changes it from true to false. A redraw can advance the revision
without a notification, even on a disabled shortcut. Query again for the
current revision before invoking. The public catalog and snapshots use the
existing allowlist. Save puts no filename, path or editor content in its ID.

In developer inspection, `Workspace::explain_row` adds an optional
`declared.action` to version 1. For a dirty file the shape is

```json
{
  "enabled": true,
  "reason": "dirty",
  "effects": ["write", "reload"],
  "source_line": 44
}
```

The line identifies the Luau declaration. The observed source line points
to the button, and the module path requires private inspection. Both refer
to the drawing module. Neither identifies the file being edited. Effects
describe what may happen. Only the host can establish that a write or
reload completed. Existing semantic controls have no inferred declaration.
Draw history alone cannot explain which input made the predicate change.

## Verification

[Core tests](../crates/moonframe-core/src/view_access/tests/save.rs) open
the shipped DevTools mod against a temporary shell, route editor changes,
query and watch Save, invoke it and press the bound shortcut. They check
the actual requests, write only the temporary file, deliver replies and
explicitly reload the workspace to verify the new shell title. They also
cover failed replies, legacy dispatch, invalid declarations and redaction.
This exercises the core boundary. The [native tests](source-files.md) cover
key delivery. Watcher latency and presentation need a separate clock.

## The dirty flag was correct and the editor was wrong

The first test saved version A, typed version B before the reply, and
confirmed that the next Save submitted B. It passed even though the
input declared A as its value. In a [fresh view](../crates/moonframe-core/src/view_access/tests/save.rs#L216),
the textbox contained `private first` where `private next` was expected.
A native editor accepting that change could replace the user's draft.
A dirty bit alone cannot prove what the person sees.

The [source editor](../app/mods/devtools/main.luau#L371) now binds to
`file.text`. The last successful read or submitted version remains in
`file.loaded` for comparison. The host can echo text the field already
shows without moving the caret. Only a successful read can replace the
draft on Revert. A new edit or save cancels the pending revert. The
[regression test](../crates/moonframe-core/src/view_access/tests/save.rs#L286)
also checks a failed read and a successful retry. Save acknowledges the
write with “Saved”. Reload is a separate observation.

The [private stream](save-session.md) changes the Save hint, rejects a
stale undo after typing and restores the original hint without file access.
The [GPUI](save-gpui.md) and [Rune](save-rune.md) runs check actual editor
contents, enabled state, input and the bytes of a disposable file. Both
hosts use the [asynchronous source service](source-files.md). Rune
requires an explicit project grant and an inspected project file.

## Cost of editing, inspection and preview

15 December 2026, Apple M4 Max, macOS 27.0.1. These samples precede
the asynchronous file service and request tickets. The [release probe](../crates/moonframe-core/src/view_access/tests/save/costs.rs)
collected [raw nanoseconds](../scripts/explorer/raw/live/devtools-save.csv)
for 64 pairs after four warmups per initial file size. Each project starts
with a valid shell padded by a Luau comment. The editor appends one byte,
then a second byte after applying the preview. All times below are in ms.

| Operation | 1 KiB median | 64 KiB median | 64 KiB p95 |
| --- | ---: | ---: | ---: |
| Editor change with the old disk binding | 0.1844 | 0.2100 | 0.2412 |
| Editor change with the draft binding | 0.1758 | 0.2186 | 0.2353 |
| Query Save | 0.0099 | 0.0127 | 0.0175 |
| Explain Save | 0.0024 | 0.0024 | 0.0047 |
| Capture owner | 0.0383 | 0.0971 | 0.1082 |
| Direct preview | 0.9896 | 1.1882 | 1.3460 |
| Submit job | 0.1242 | 0.1672 | 0.1933 |
| Worker replay | 0.5623 | 0.6057 | 0.8203 |
| Validate return and stage | 0.5010 | 0.6784 | 0.8676 |
| Host work with worker | 0.6289 | 0.8443 | 1.0673 |
| Elapsed preview with worker | 1.1980 | 1.4735 | 1.8384 |
| Apply | 0.0086 | 0.0791 | 0.0865 |
| Preview recovery, synchronous | 1.0191 | 1.2904 | 1.5221 |
| Recover | 0.0084 | 0.0786 | 0.0872 |

For 64 KiB the draft binding added 8.6 microseconds to the median edit.
The worker cut median host preview work by 29%. Elapsed preview time
grew by 0.2853 ms. The largest remaining single host operation here is
the synchronous recovery preview.

Each pair alternates which editor runs first. The control loads a private
copy of the same module with just the old value binding. Edit timing
starts after constructing the field message and ends when the workspace
returns. Query, explanation and capture run separately on the draft
version. The two preview paths share one capture, alternate order every
two pairs and must produce equal trees. The driver checks one changed
text, retained owner state after recovery and no outgoing requests.
The host total is submit plus stage per pair. The median averages ranks
32 and 33. The p95 uses rank 61. This measures the core only, excluding
native input, transport, painting, write, reload and display.

```sh
cargo test --locked --release -p moonframe-core --lib -- view_access::tests::save::costs::paired_save_cost --exact --ignored --nocapture --test-threads=1
```
