# Explain a built row and replay Explorer

## Inspect the running owner

A developer host can ask its existing Workspace about one logical control.
Authorize the owner and developer access first. An operating grant to click
a row gives no permission to inspect source or dependencies.

```rust
let owner = "explorer#files";
let target = SemanticAction {
    action: "explorer.select".into(),
    id: "/sample/main.rs".into(),
};
// After mounting, before the interaction. Enabling starts a fresh history.
ws.trace_view(owner, true);
// Dispatch the interaction through the host, then inspect the current row.
let report = ws.explain_row(owner, &target, false)?;
ws.trace_view(owner, false);
```

The version 1 report is core Data. A host can convert it with
`moonframe_providers::to_json`. The lookup follows visible panes, open
overlays and built list rows within the exact owner. A missing or duplicate
action and ID, or a walk exceeding 50,000 nodes, returns an error. No view
runs and no offscreen row is requested. A reused path can refer to a new file.

| Field | Evidence |
| --- | --- |
| `observed.selected`, `disabled` | Flags on the built control, including default false values. |
| `observed.source_line`, `module_path` | Node construction line when recorded and, with private access, the owning module's source path. A helper may supply the line. |
| `observed.draw_cause`, `reads` | Owner's latest cache miss or row work and top-level app keys read, or `"all"`. A cache hit retains the cause. |
| `observed.last_event` | Last traced owner update or draw attempt, outcome and draw cause if applicable. Null without a sample. |
| `observed.owner_has_error` | A load, update, view or child error can coexist with retained output. |
| `declared.classes` | Classes attached to the built node. |
| `declared.selection` | Optional [selection reason](selection-reasons.md) and the same boolean used to render the row. |
| `declared.action` | A button's optional [availability and effects](save-action.md). |
| `unknown` | Selection predicate on undeclared controls, plus winning style, allocated bounds and presentation. |

For example, `selection = ui.selection("open_item", props.selected == item.id)`
on a conversation row reports the predicate and result. Its operands stay
local. The [client examples](../scripts/explorer/raw/live/row-replies.json)
show requests for two synthetic targets and their redacted answers.
The host supplied the target IDs. They are outside the explanation.
Query the revision again before explaining a selection after navigation.
The same highlighted row can [change reason](live-width.md#which-files-draw-did-we-inspect)
without changing the selected bit.

A recorded update documents delivery. Neither the message that set a value
nor a particular read's influence on a row follows from the order of events.
Layout and presentation require separate host evidence.

With `false`, only built-in app keys, `files` and the classes `selected`,
`tree-row`, `tree-selected` and `tree-ignored` can appear by name. Other
app keys are also hidden inside cause strings. With `true`, names and a
UTF-8 module path up to 4,096 bytes are private developer data. Each list
considers its first 32 names of at most 256 bytes each. The corresponding
`*_omitted` flag records any exclusions. Neither mode copies target IDs,
labels, state, props, messages or read values. The caller controls any
separate logging of the target.

## Reproduce the sidebar interaction

```sh
recording=$(mktemp)
just explorer explain > "$recording"
just explorer explain-replay "$recording"
```

Each command opens a fresh headless workspace with the checkout's Explorer,
editor, their component dependencies and a minimal shell. The fixed synthetic
files input uses virtual lists. The scenario expands `/sample/src`, checks
the exact listing request and supplies the expanded input. It selects
`src/main.rs`, checks the change in the row and absence of a tab request,
then opens `readme.md` and checks the editor's Markdown tab intent and both
selection flags. No provider or host executes requests. No editor window
opens. The scenario reads no project directory or user file bodies.

The recording contains the two approved listings, fixed action targets,
checked requests, redacted row reports and per-file FNV-1a fingerprints
of the exact staged Luau bytes. Fingerprints detect drift without providing
authentication. Replay reads at most 32 KiB plus one overflow byte, checks
source and inputs before opening the workspace, runs only the fixed actions
and compares the entire JSON value. Each staged source is limited to 256 KiB.
Use a trusted checkout. A recording cannot supply code or arbitrary state.

This reproduces the synthetic sidebar scenario only. It does not capture
a live user's directory, renderer geometry, host environment or timing.
Existing `isolate`, `trace` and `replay` retain their formats and privacy
limits. Treat those directory recordings as private.

## Verification

On December 15, the 4,611-byte recording replayed byte-for-byte. The
`src/main.rs` row went from unselected with `tree-row` to selected with
`tree-row` and `tree-selected`. Both reports recorded a `files` read.
The last draw cause changed from a files revision to message delivery.
The next open requested a Markdown editor tab rooted at `/sample`.

```sh
cargo test --locked -p moonframe-core --lib workspace::explain::tests
cargo test --locked -p moonframe-docs --example explorer explain::tests
```
