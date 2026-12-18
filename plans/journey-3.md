# Which text displays the disabled reason?

For a current disabled Run B, the authorized explanation returns
`declared.reason_display` with `key = "disabled_reason_prefix"` and
`source_line = 386` in this version. That [text constructor](../app/components/command-palette.luau#L386)
is distinct from both label and fallback detail. The [prefix literal](../app/components/command-palette.luau#L11)
is the first statement. Empty by default, it applies to displayed nonempty
disabled reasons across the component, including private commands. Only
commands with a public action opt into the [typed tag](../types/moonframe.d.luau#L577).

The [bounded scan](../crates/moonframe-core/src/workspace/explain/sites.rs#L17)
requires one tagged, nonempty text under the disabled declaration.
It counts tags before deduplicating lines. A duplicate, nested control,
missing line, failed draw or incomplete scan leaves `reason_display` unknown.
Untagged components retain the earlier behavior. No text, label, prefix,
path or private input enters the new report field or public catalog.

This is the author's declaration about a built text. A helper can stamp
its owner's call site. The line alone proves neither visibility nor
the cause of unavailability. Keep inspection, trusted source verification,
restricted edits, preview and host approval separate. Request a fresh pick
and approval for undo. The report adds no redraw, timer or file access.

## Checks

19 core tests and 3 palette tests passed. The [palette test](../crates/moonframe-core/tests/command_palette.rs#L253)
uses the actual parent and production component in a temporary project.
All four looks showed Run B with “Save first”. Rewriting the scratch
literal produced “Unavailable: Save first”. Reordering and changing the
query to “ru” gave “Unavailable: Needs sync”. Restoring the original
source kept “Needs sync”. This test fills the field and reloads directly.
Native Backspace, hit testing, approval and watcher checks belong to the
shared journey. No timing samples were taken here.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe-core --lib --test command_palette -- workspace::explain:: schema::tests:: reason_ disabled_rows_keep_detail_without_a_reason demo_only_publishes_opted_in_ids_and_keeps_the_visible_reason_local
target/tools/luau-lsp-1.70.1/luau-lsp analyze --flag:LuauSolverV2=true --platform=standard --definitions=@moonframe=types/moonframe.d.luau app/components/command-palette.luau
just component-types-check
```
