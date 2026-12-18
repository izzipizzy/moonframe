# Where did the disabled command come from?

The headless demo returned `unavailable` for `demo.choose` / `reload`.
The [WindowAgent test](pick-5.md) also verified that the picked command's
explanation matched core, including the callback definition on line 170.
Both clients use [the v1 report](../crates/moonframe-core/src/workspace/explain.rs#L118).
An operating grant alone reveals none of these sites.

| Field | Demo result | Meaning |
| --- | --- | --- |
| `declared.action.source_line` | [166](../app/components/command-palette.luau#L166) | Owner call site for the declaration |
| `declared.action.availability_line` | [170](../app/components/command-palette.luau#L170) | Definition of the Luau function that returned disabled |
| `observed.source_line` | [409](../app/components/command-palette.luau#L409) | Built row's owner call site |
| `observed.display_sites.text_owner_lines` | [399](../app/components/command-palette.luau#L399), [400](../app/components/command-palette.luau#L400), [419](../app/components/command-palette.luau#L419) | Text nodes' owner call sites, including a keyboard shortcut helper |

Start with [picked](pick-5.md) and pass its owner, revision, action and ID
to an authorized `explain`. After a stale reply, pick again. With separate
source access, check those one-based lines against the loaded version.
In this demo the callback maps a boolean to a reason. Follow its argument
back to the [availability map](../app/components/command-palette.luau#L154)
to see how duplicates and disabled commands affect it. For a presentation
change, follow the text at 400 back to the [detail expression](../app/components/command-palette.luau#L381)
and check both layout branches. These are findings from reading source.
The report cannot distinguish duplicate IDs from an explicit disable,
identify the reason text, prove visibility or approve an edit. Keep
`availability_inputs`, `reason_display` and `effect_outcome` unknown.

## Evidence and limits

The [prelude](../crates/moonframe-core/src/prelude.luau#L155) records
only disabled bindings. The [VM](../crates/moonframe-core/src/vm.rs#L172)
uses the actual callback's definition line only when its source chunk
matches the owner. A private table with weak declaration keys stores
numbers. Foreign helpers, cloned or handmade declaration tables and
missing debug information yield null. A function shared by multiple
commands or several functions on one line still require source review.
Enabled controls also return null because their callbacks are unrecorded.

[Display hints](../crates/moonframe-core/src/workspace/explain/sites.rs)
use existing Luau line stamps on built text. Stamps can be supplied by
the app and can denote helper use sites. Treat them as navigation hints.
The scan visits at most 64 descendants through plain stacks, stops at
independent controls and mounts, and returns up to eight distinct lines.
Skipped content, missing stamps or a cut short scan set `incomplete`.
Failed or invalidated draws suppress the sites even when a sleeping
owner still has the same revision. No inspection runs a view or reads
source files. The VM installs one private callback at setup. No timer,
idle work or ordinary element instrumentation was added.

## Checks

23 focused core tests passed, including helper ambiguity, registry
collection, stale recovery, sleeping owners, bounds and Save. The headless
demo rejected mismatched revisions and omitted paths, labels and disabled
prose. Use the [audit setup](agent-audit.md#reproduce) with the current
unmodified demo and component.

[Timing samples](../scripts/explorer/raw/live/pick-3-rows.csv) use the
[nine-row fixture](seven-3.md#core-costs) with 16 warmups. Alternating
typed updates produced 64 enabled and 64 disabled inspections. Disabled
reports took 10.5 µs median and 15.2 µs p95, enabled reports 9.5 and 14.4 µs
(nearest rank). These are unoptimized core measurements on a shared
machine, without transport or native presentation. The two cases also
differ in click binding. This run cannot isolate instrumentation cost.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe-core --lib -- workspace::explain:: devtools_save_tracks_the_in_flight_snapshot_across_both_routes stateful_component_rebuilds_scrolled_rows_from_in_memory_library_and_inputs elements_carry_the_line_of_the_mod_that_built_them view_access::tests::rows:: vm::tests::
cargo test --locked -p moonframe-core --lib workspace::explain::rows::costs -- --ignored --exact --nocapture
```
