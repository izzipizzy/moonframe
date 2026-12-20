# Why the time moved in Relay

The [shared conversation list](../app/components/conversation-list.luau#L311)
evaluates one `time_inline` rule per nonempty list. The shipping value of
`TIME_BELOW_MINIMUM` is **0**. A trusted host can change that one literal
to **280** in a disposable project. The [sidebar](../examples/relay/mods/sidebar/main.luau#L148)
opts in for pinned, recent and archived groups. Other users of the list
keep the original inline layout and keys, even with the edited source.

| Pane input | Original | Reviewed 280 pt candidate |
| --- | --- | --- |
| Unknown | Inline | Inline pending measurement |
| 260 pt | Inline | Under the name, before the preview |
| 280 or 320 pt | Inline | Inline |
| No time supplied | No label or decision | No label or decision |

The [probe](../examples/relay/mods/sidebar/main.luau#L189) spans the pane
outside both padding and the right border. Placing it inside the border
made GPUI report 259 for 260 while Rune reported 260. The probe is an empty
floating strip with no height. A fixed `paneWidth` mount prop suppresses it.
In the reusable component, `adaptive_time = true` opts in, `pane_width` takes
precedence over `measured_width`, and the optional `unknown_shown` flag
defaults to false for prior users of `ui.width_decision`.

## Reading the checked row

An authorized host with the actual checked node can call
[`Node::public_layout()`](../crates/moonframe-core/src/node/width.rs#L202).
For the edited narrow case, `feature = "time_inline"`, `input = "measured"`,
`width = 260`, `comparison = "<"`, `minimum = 280` and `shown = false`
explain why the timestamp left the name line. It still exists. The report
includes the owner call line when available. It omits a component source path,
the minimum declaration line, labels, keys, conversation IDs and messages.
Unknown input omits the width and comparison. A threshold review rejects
a changed fallback even if the current sample is numeric.

The host must associate the node with the current draw and authorize any
disclosure. A retained node describes its own draw. This API neither resolves
a stale pick nor exposes a selection action. Relay still handles a private
click via its provider. Passing the full node, local inspector context or
click message to a client would break that boundary.

For a virtual list, the [reuse window](../app/components/conversation-list.luau#L194)
distinguishes disabled, inline and below. Within a band it shares frozen
children and refreshes the root decision, including the exact input and
call site. The Rust reader still checks rows containing userdata. Virtual
rows reserve 84 points in the narrow band and 64 otherwise, including
rows with no time, keeping a uniform height without scanning the dataset.
Relay itself uses ordinary columns.

## Release timing on 17 December 2026

The [probe](../crates/moonframe-core/tests/relay_runtime.rs#L337) alternates
selection via `Workspace::set_host` on 24 synthetic conversations. It rotates
three workspaces in one optimized binary, discards 20 warmups per case and
keeps 200 samples per case. Both original Luau files match revision
`3315d225`. The new views receive a 260-point measurement before timing.
The timer includes publication and checked view construction. It excludes
fixture generation, measurement dispatch, rendering and display latency.

| Luau pair | Median ms | p95 ms | Max ms |
| --- | ---: | ---: | ---: |
| Original | 0.910 | 1.035 | 7.296 |
| Opted in, minimum 0 | 0.912 | 1.027 | 10.945 |
| Opted in, minimum 280 | 0.914 | 1.042 | 2.586 |

[Samples](../scripts/explorer/raw/relay-runtime/cost-border.log) and
[summary](../scripts/explorer/raw/relay-runtime/timings-border.log) use
nanoseconds and nearest-rank p95. Builds ran concurrently. One inline
publication exceeded the 8.33 ms frame budget. This run cannot attribute
the outlier or establish a frame guarantee. Earlier logs named `cost` and
`cost-final` predate the border correction.

## Reproduce

Run from the repository root. Omit `RELAY_BASE` for the two new cases only.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
just types app
just types examples/relay
just component-types-check
cargo test --locked --offline -j2 -p moonframe-core --test relay_runtime --test explain_width
cargo clippy --locked --offline -j2 -p moonframe-core --all-features --test relay_runtime --test explain_width -- -D warnings
base=$(mktemp -d)
git show 3315d225:app/components/conversation-list.luau > "$base/before.luau"
git show 3315d225:examples/relay/mods/sidebar/main.luau > "$base/sidebar-before.luau"
RELAY_BASE="$base" cargo test --release --locked --offline -j2 -p moonframe-core --test relay_runtime -- relay_cost --ignored --nocapture
```

[All twelve focused tests passed](../scripts/explorer/raw/relay-runtime/suite-border.log).
The [first compile](../scripts/explorer/raw/relay-runtime/suite1.log) used
an ambiguous conversion. The [next fixture](../scripts/explorer/raw/relay-runtime/suite2.log)
passed props without a mount ID. The corrected fixed mount uses
`sidebar#fixed`. The release probe runs separately. The unrelated manual
Explorer benchmark was skipped.
