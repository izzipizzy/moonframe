# Why a row is highlighted

[Explorer](../app/mods/explorer/main.luau#L219) can keep a file highlighted
while changing the comparison that controls the highlight. In a two-file
tree I selected the first file, then pressed Down in the filter. The new
draw still reported `selected = true`. The declaration changed from
`selected_item` to `keyboard_cursor`. The action revision changed too.

## Declare the comparison at the row

The [Luau helper](../crates/moonframe-core/src/prelude.luau#L130) takes
a predicate name and the boolean result of that comparison. Use
`selection` in place of `selected` on a row, column or item. The
[types](../types/moonframe.d.luau#L277) and
[reader](../crates/moonframe-core/src/node/read/common.rs#L125)
limit the predicate to three names. A second `selected` field, an
unrecognized predicate or a nonboolean result fails validation.

```luau
local selection = if state.cursor
    then ui.selection("keyboard_cursor", cursor)
    else ui.selection("selected_item", at.path == state.selected and state.selectedRoot == root)
```

Explorer uses `selection.selected` to choose its class and passes that
same declaration to the row. The cursor takes precedence across the
whole list. When it moves away from a stored selection, the stored file
gets `keyboard_cursor` with a false result. Clearing the cursor restores
the path and root comparison. The name identifies the active comparison.
A filter update can also set the cursor, so it does not tell us which
physical event happened last.

The [conversation list](../app/components/conversation-list.luau#L63)
uses `ui.selection("open_item", props.selected == item.id)`. The same
component can render an inline list or virtual rows. Declaring selection
does not opt a conversation into public discovery. That still requires
the component's `action` prop and an authorized host.

## Read one current draw

Use the [existing inspection route](../crates/moonframe-providers/src/window_agent/actions.rs#L169).
Query the named action on the picked owner. Send `explain` with that owner,
action, ID and current revision. A stale revision requires another query.
The host still checks inspection permission independently of action access.

The [report](../crates/moonframe-core/src/workspace/explain.rs#L146)
adds just this object under `declared` for the cursor example.

```json
{"selection":{"predicate":"keyboard_cursor","selected":true}}
```

The node's existing selected bit drives both renderers and
`observed.selected`. The extra node metadata is one optional enum.
No paths, compared IDs, labels, messages, arbitrary reason strings or
state travel in the declaration. Ordinary action catalogs and queries keep
their existing fields. The report is built on demand. Inspection neither
runs the view again nor installs a per-frame observer.

A declaration is an assertion from the author. The framework checks its
shape and uses its boolean. It cannot prove the comparison was named
correctly. For an undeclared row, even with the class `tree-selected`,
`declared.selection` stays absent and `selection_predicate` stays unknown.
The winning style, allocated bounds and presentation remain unknown here.
A row outside the built window cannot be explained. Selection subscriptions
can miss a reason-only change when the observed bit stays the same.
Re-query when the draw changes.

## Observations

The [core tests](../crates/moonframe-core/src/workspace/explain/selection.rs#L224)
mount the actual Explorer and load the
[Inbox example owner](../crates/moonframe-docs/examples/inbox/owner.luau)
with the shipped conversation component. Inputs are synthetic. The tests
dispatch the actual semantic clicks and the Explorer filter's bound key
messages. They check that the reported value agrees with the action
snapshot, that a prior revision cannot be invoked and that explanation
does not increment the view count. These tests cover the workspace.
Native key transport and client permission checks are separate.

| Step | Row | Declared predicate | Selected |
| --- | --- | --- | --- |
| Initial draw | File 1 | selected_item | false |
| Select file 1 | File 1 | selected_item | true |
| Down | File 1 | keyboard_cursor | true |
| Down again | File 1 | keyboard_cursor | false |
| Same draw | File 2 | keyboard_cursor | true |
| Escape | File 1 | selected_item | true |
| Initial Inbox | Thread 2 | open_item | false |
| Open thread 2 | Thread 2 | open_item | true |

[Raw observations](../scripts/explorer/raw/live/selection-observations.csv)
include owner revisions from one run. Revisions are opaque and change
across runs. The Explorer control reported line 232. The component-built
Inbox row had no owner source line, left blank in the CSV. Removing thread
2 from the built window made explanation fail. Rebuilding it restored
`open_item` with a true result.

## Cost

15 December 2026, Apple M4 Max, macOS 27.0.1. Two release test binaries
used the same [probe](../crates/moonframe-core/src/workspace/explain/selection.rs#L112)
and embedded their respective Luau sources. The baseline preceded the
declaration and node changes. The working checkout was shared, so this is
a workload comparison under concurrent development. The four processes
ran in baseline, changed, changed, baseline order. Each owner had 32 built
rows, eight warmups and 32 recorded samples per process. The
[raw timings](../scripts/explorer/raw/live/selection-costs.csv) are
nanoseconds. These are medians over 64 samples per owner per version.

| Owner | Timed call | Before (µs) | After (µs) |
| --- | --- | ---: | ---: |
| Explorer | Update | 438.146 | 457.292 |
| Explorer | Action query | 17.084 | 17.459 |
| Explorer | Explain | 1.375 | 1.688 |
| Inbox | Update | 852.709 | 878.917 |
| Inbox | Action query | 35.105 | 35.500 |
| Inbox | Explain | 2.084 | 2.334 |

The update median rose 4.4% for Explorer and 3.1% for Inbox. Updates
alternate the cursor or open item between rows 1 and 2 using
`Workspace::send`. That includes the Luau view and node conversion.
The separate intervals cover `query_action` and `explain_row` on the
same draw. The probe excludes fixture setup, provider work after dispatch,
JSON encoding, transport, native layout and screen presentation. It does
not measure allocations or establish a latency guarantee.

### Reproduce

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe-core --lib -- workspace::explain:: --test-threads=1 --nocapture
cargo test --locked --release -p moonframe-core --lib -- --ignored --exact workspace::explain::selection::costs --test-threads=1 --nocapture
```

For a comparison, retain the executable Cargo prints for each version
and run its ignored cost test in the order above. The baseline needs the
probe and its fixture helper in the earlier source tree. The correctness
tests that assert declarations apply to the updated version.
