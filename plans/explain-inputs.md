# One permitted guard argument

16 December 2026, starting at `e4a2ea22`.

The disabled close button on the selected API tab can now answer a narrow
question. The [recorded explanation](../scripts/explorer/raw/live/explain-inputs-session.json#L319)
reports `pinned = true` from the argument to the guard defined at line 25
of the [demo](../app/components/demos/tabs.luau#L25). The declaration is
at line 33 and the owner's use site is at line 123. All three concern the
same drawn action and revision. A [read without the grant](../scripts/explorer/raw/live/explain-inputs-session.json#L55)
only gives the disabled result, reason and sites, with `availability_inputs`
still unknown.

## Contract

1. In [ui.declare_action](../crates/moonframe-core/src/prelude.luau#L136),
   add `guard_input = "pinned"` alongside `available = can_close`. Supply the
   boolean to the usual row or button binder. The optional name must be a
   1–64 byte ASCII identifier. The runtime rejects other arguments before
   invoking the guard. The generic Luau type describes the optional name,
   leaving this conditional type constraint to runtime. Ordinary actions can
   still take arbitrary private state.
2. The binder invokes the actual callback once. Only an owner-local guard
   with known definition line can produce evidence. The VM uses a weak key
   for the frozen opt-in declaration, retaining the original frozen semantic
   target, name, argument and line. The reader checks target table identity.
   Copying a declaration or substituting a semantic table loses evidence.
   The built node keeps the name and boolean privately. It retains no
   closure, target copy or state table for this feature.
3. The host first authorizes inspection. Call
   [Workspace::explain_action](../crates/moonframe-core/src/workspace/explain.rs#L130)
   with owner, action scope, target, the revision from query, and either
   `None` or the exact permitted name for that owner and target. The same
   borrow enforces scope, uniqueness and revision before reading the node.
   An invalidated or broken owner cannot contribute the input. The existing
   `explain_row` with either privacy setting and the ordinary action catalog
   omit it.
4. The existing report gains `declared.availability_input` only on a match.
   Its fields are `name`, boolean `value`, `source = "guard_argument"` and
   `revision`. The callback definition is `declared.action.availability_line`.
   Other dependencies remain in `unknown` as `other_availability_inputs`.
   With no match the report omits the object and lists `availability_inputs`.
   The effect outcome remains unknown in both cases.

The [example host](../crates/moonframe-docs/examples/actions.rs#L214) grants
one named argument at startup with `--inspect --app DIR --owner shell
--guard-input demo.close api pinned`. This allows the usual five-field
`explain` request. Extra request fields cannot confer authority. An
inspection-only app session can run with capture and operation disabled.
The checker verifies both denials, stale reads, foreign owners, the other
tab and a client attempting to grant itself an input. The [window adapter](../crates/moonframe-providers/src/window_agent/actions.rs)
also supports `with_guard_input(target, name)` before picking. Inspection
requires separate permission. Only the exact picked action on its original
owner and revision may disclose the matching name. [Provider tests](../crates/moonframe-providers/src/window_agent/tests/guard_input.rs)
cover the live grant. The wire request cannot supply it. Release clears it.

The author supplies the name. It does not prove a state path, that the
guard consulted this argument or that the argument alone determined the
answer. Cached bindings describe the argument from binding time. There is
no reevaluation during inspection, closure tracing, arbitrary table
traversal, or promise that a queued action is still allowed. A trusted
host should grant only reviewed inputs. Even one boolean can be sensitive.
The new private field also means external Rust code cannot construct
`ActionDeclaration` with a struct literal. The workspace builds it through
the node reader.

## Evidence

* [Runtime cases](../crates/moonframe-core/tests/explain_inputs.rs#L122)
  rotate API to the last slot, verify selection and its true pin, reject
  the old revision, unpin and repin the same ID and verify each guard
  result. The synthetic Sync button changes its argument while a private
  condition keeps it disabled. Both explanations show the actual supplied
  values. Other cases cover a missing declaration opt-in, missing or wrong
  grants, a failed draw, copied evidence, target substitution, invalid
  values, frozen declaration mutation and repeated read-only inspection.
* Five new runtime cases, one timing probe, eleven core regression cases,
  eleven action-host tests and four tab example tests passed. Three GPUI
  and three Rune tests passed with the same demo, covering the shortcut,
  pinned selection and a background close following reorder. These exercise
  renderer test runtimes without taking focus. The inspection proof runs
  through the shared runtime and the offline example host.
* Strict Luau checks on the copied demo and its two component sources,
  generated component types, core and example Clippy, scoped Rust formatting,
  file size and sorting passed. The combined docs formatting check reported
  concurrent changes in `owner_trials.rs`, left to its owner. Workspace
  all-feature Clippy and archival belong to integration.

## Debug cost

[Paired samples](../scripts/explorer/raw/live/explain-inputs-cost.json)
use two separately built executables on the same Mac. The [probe](../crates/moonframe-core/tests/explain_input_cost.rs)
alternates enabled and disabled draws of 24 rows. Each process discards
16 warmups per arm then records 64 observations. Six consecutive pairs
alternate build order, yielding 384 samples per build and arm. Both builds
run the same Luau. The base ignores the optional field. Draw covers the
message, update and workspace settlement. The second interval includes a
query and redacted explanation of row 24. Values below are microseconds.
The last column is the median of the six differences between process
medians, after minus before.

| Stage | Before p50 | After p50 | Before p95 | After p95 | Paired change |
| --- | ---: | ---: | ---: | ---: | ---: |
| Ordinary draw | 481.0 | 481.9 | 530.3 | 549.9 | +2.3 |
| Ordinary query and explain | 53.9 | 53.7 | 64.5 | 65.1 | +0.3 |
| Opted-in draw | 480.0 | 540.0 | 535.4 | 657.6 | +60.7 |
| Opted-in query and explain | 53.4 | 52.3 | 63.8 | 66.3 | −0.7 |

Ordinary draws varied in both directions. Opting in cost 40–88 µs per
24-row draw across the six pairs. On the actual tabs demo, 64 alternating
pairs of revision-checked reads after 16 warmups gave medians of 41.50 µs
redacted and 42.58 µs permitted. These are in-process debug costs, excluding
GPU presentation, transport and native event handling.

The [earlier pilot](../scripts/explorer/raw/live/explain-inputs-pilot.json)
reparsed each opted-in semantic target and retained a duplicate. It
measured +263.7 µs per 24 rows during competing builds. That prompted the
frozen identity check. The pilot's base median was also over twice as
large, so the difference across campaigns cannot isolate that optimization.

## Reproduction

Run from the repository root. For the baseline, build the same standalone
`explain_input_cost.rs` test in a source snapshot of `e4a2ea22` and save
the executable printed by Cargo before rebuilding the changed core. Use
the printed paths for BEFORE, AFTER and INPUTS (the new `explain_inputs`
test binary). The checker uses exclusive creation. Choose fresh outputs.

```sh
rail() { /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- timeout 235 "${@:2}"; }
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
rail base cargo test --locked --offline -p moonframe-core --test explain_input_cost
rail inputs cargo test --locked --offline -p moonframe-core --test explain_input_cost --test explain_inputs
rail guards cargo test --locked --offline -p moonframe-core --lib -- workspace::explain::rows vm::tests::discarded_disabled_guards view_access::tests::rows --skip workspace::explain::rows::costs
rail examples cargo test --locked --offline -p moonframe-docs --example actions --example tab_actions
rail cli cargo build --locked --offline -p moonframe-docs --example actions
rail rune cargo test --locked --offline -p moonframe-rune --lib -- tests::tab_actions:: --test-threads=1
rail gpui cargo test --locked --offline -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging,studio -- e2e::tab_actions:: --test-threads=1
rail core-lint cargo clippy --locked --offline -p moonframe-core --tests --no-deps -- -D warnings
rail cli-lint cargo clippy --locked --offline -p moonframe-docs --example actions --no-deps -- -D warnings
rail fmt cargo +nightly-2026-06-20 fmt -p moonframe-core -- --check
rail cli-fmt rustfmt +nightly-2026-06-20 --edition 2024 --config skip_children=true --check crates/moonframe-docs/examples/actions.rs
rail sorted just check-sorted
rail size just check-file-size
rail generated just component-types-check
work=$(mktemp -d target/explain-inputs.XXXXXX)
mkdir -p "$work/app/components"
cp app/.luaurc "$work/app/"
cp app/components/{tabs,segmented}.luau "$work/app/components/"
cp app/components/demos/tabs.luau "$work/app/main.luau"
rail types python3 -I scripts/luau-types.py target/tools/luau-lsp-1.70.1/luau-lsp "$work/app"
rail session python3 -I scripts/explorer/explain_inputs.py "$work/session.json" --session target/debug/examples/actions "$work/app"
rail pairs python3 -I scripts/explorer/explain_inputs.py "$work/cost.json" --cost "$BEFORE" "$AFTER" "$INPUTS"
```
