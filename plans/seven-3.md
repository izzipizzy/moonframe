# Explaining a picked command

15 December 2026 · [Milestone](framework-progress.md#next-milestone) · [Earlier audit](agent-audit.md#command-palette)

A typed row and Save now share the [same v1 report](../crates/moonframe-core/src/workspace/explain.rs).
The declaration supplies `enabled`, a closed reason token, effects and the
owner line of the declaration. The observation supplies the built control’s
line and disabled bit. A disabled typed row has no local click. A plain
named click supplies neither a reason nor an effect. The report lists both as
unknown. No label, disabled prose, ID, operand, state or path is needed.

## Palette check

I ran the headless `actions` example against the shipped demo in a
temporary app with the child owner granted explicitly, as in the earlier
audit. I read the catalog, explained both public targets at that revision
and retried each with a mismatched revision. Both retries returned
`stale`. The `theme` row reported available and enabled. The `reload`
row reported unavailable and disabled. Both declared `send` and
`keyboard_cursor` selection. Both pointed to the
[declaration](../app/components/command-palette.luau#L166) and the
[row constructor](../app/components/command-palette.luau#L409).
The replies omitted the labels and the demo’s disabled message. The
public reason answers whether the command passed its guard. It cannot
explain the underlying business rule or prove parent receipt.

## Source and freshness

The [VM setup](../crates/moonframe-core/src/module.rs) now matches the
chunk loaded for a stateful component, `components/<name>`. The instance
key still identifies live logs and replay stays silent. This uses the
existing bounded stack lookup at construction. Explanation adds no draw,
file read, callback or timer. Lines refer to calls in the owning source.
For an inline stateless helper this can be the use site. A deferred helper
such as the Inbox list callback can run with no owner frame. Missing control
and declaration sites stay null and appear separately in `unknown` as
`source_line` and `action_source_line`. They confer no editing authority.

Hosts still check inspection access and the target’s current revision
through `query_action` before calling `explain_row` on the same borrow.
The local method can inspect a retained tree after a failed draw. It marks
`owner_has_error` and unknown `current_availability` while the public query
returns stale. A successful recovery clears that unknown. The owner’s read
set and draw cause cannot identify which values the guard used. For typed
actions `availability_inputs` and `effect_outcome` remain unknown, as do
winning style, allocated bounds and presentation.

## Core costs

The [fixture](../crates/moonframe-core/src/workspace/explain/rows.rs)
mounts a real stateful Luau component with nine rows. Each sample sends a
boolean update, then explains the last row once with tracing off and checks
that inspection ran no views. Availability alternates in the typed case.
The baseline already had the new parser. Its explanation omitted the
declaration and treated disabled rows as enabled. The final run checks the
correct disabled bit. Both runs discarded 16 warmups per case and kept
128 samples per case on the same machine in the unoptimized test profile.

Nearest-rank p50 / p95 / p99 in microseconds, rounded to one decimal.

| Build | Binding | Send and rebuild | Redacted explanation |
| --- | --- | ---: | ---: |
| [Before](../scripts/explorer/raw/live/seven-3-before.csv) | Plain | 481.4 / 2802.8 / 4176.3 | 17.0 / 36.3 / 79.5 |
| Before | Typed | 754.7 / 2410.7 / 4495.8 | 23.6 / 40.9 / 341.3 |
| [After](../scripts/explorer/raw/live/seven-3-after.csv) | Plain | 379.8 / 463.8 / 580.8 | 12.3 / 19.4 / 29.7 |
| After | Typed | 483.1 / 558.5 / 636.0 | 15.2 / 26.8 / 36.3 |

In the final run the typed report cost about 3 µs more at the median than
the plain one. Both builds shared the machine with concurrent development.
The baseline had much wider tails even for plain updates, so the difference
between builds cannot establish a speedup. This excludes catalog lookup,
transport, allocation counts and native frames.

Reproduce the timing run from the repository root.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked -p moonframe-core --lib workspace::explain::rows::costs -- --ignored --exact --nocapture
```
