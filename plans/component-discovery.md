# Discovering the scope of a shared component edit

A trusted host can start with one picked draw and find every loaded user
of an authorized component in that workspace. The host still chooses
the component and independently grants each owner and its inputs.
A grant can cover an owner that never imported the component. Discovery
filters those grants out. One ungranted consumer blocks the entire result.

## Contract

[`Workspace::component_consumers`](../crates/moonframe-core/src/workspace/capture/edit/library.rs)
takes the component name, picked owner, picked draw revision and a slice
of `CaptureGrant` values. The host gets back matching grants from its own
slice paired with opaque current revisions. It can pass each revision to
`capture_component` for a separate, bounded capture. Keep both the grants
and the results private. A read permission on an action cannot authorize
this operation.

- The picked owner must have actually loaded that component and its
  revision must still match. A remount with the same key invalidates it.
- The scan checks one name in each existing Luau import cache, including
  the shell, mods, instances and demos. It runs no Luau, follows no new
  imports and reads no files. Dynamic and transitive imports count even
  after the view takes a different branch. The VM retains them.
- Duplicate grants are rejected. There is no partial enumeration or
  callback for an unfamiliar owner. Each matching owner must also pass
  the normal draw and input checks. A sleeping pane with an invalidated
  draw blocks discovery until a fresh draw exists. Discovery never wakes it.
- The host must still capture, preview and review the result. A revision
  cannot guarantee that a particular state fits the capture limits.
  Scoped libraries and consumers without a reviewable mod draw remain
  unsupported. Cache membership describes potential impact within one
  workspace. It cannot identify the precise call that drew the picked row,
  other workspaces or future consumers.

The [shared native Inbox driver](../crates/moonframe/src/e2e/inbox_review.rs)
queries the selected `inbox.open` action on left/a and discovers the
consumers of `conversation-list`. It grants left only the left feed and
right only the right feed. After a newer left draft, undo starts from
right/b and must rediscover left. The fixture supplies the selected target
and trusted component name. It uses the real current action revision.
The [earlier frame observations](inbox-native-review.md) predate discovery.

[ComponentReview](../crates/moonframe-providers/src/window_agent/proposal/module.rs)
rechecks the full current membership, draws and loaded source at approval.
Both discovery and approval use the same cache traversal. A later import
can invalidate the set even if the original picked owner is unchanged.
A changed peer invalidates its own token and the old review. The worker
separately checks the displaced file bytes. Approval does not lock the
workspace through publication or reload.

## Measured cost

The [raw paired batches](../scripts/explorer/raw/live/component-discovery-v1.csv)
come from a local macOS release build. The table divides each nanosecond
total by 32,000 to report microseconds per call for a batch of 32.
The known-owner control starts with the exact consumer
list and asks for a current revision per grant. Discovery gets the same
allowlist and a picked revision, checks cache membership across the
workspace and validates the draws. Both return the same owner/revision
pairs. Each case had one untimed pair and 32 timed pairs with alternating
order. The p95 column uses the 31st of 32 sorted batch averages.

| Loaded mods | Consumers | Known median µs | Discovery median µs | Discovery p95 µs |
| ---: | ---: | ---: | ---: | ---: |
| 2 | 2 | 0.380 | 1.171 | 1.372 |
| 64 | 2 | 0.384 | 10.420 | 14.859 |
| 64 | 64 | 13.943 | 43.835 | 50.367 |
| 256 | 2 | 0.387 | 48.878 | 67.966 |
| 256 | 256 | 60.812 | 215.910 | 253.883 |

Each workspace also has a shell. The synthetic mods each have a small
view. Consumers directly import one component and read one input.
Even with two consumers, more loaded VMs increase scan time. Discovery
runs on demand and adds no per-frame bookkeeping. These measurements
exclude app startup, locating the pick, capture, replay, review, disk
access and rendering. They describe warm batches on one machine under
concurrent development load.

## Reproduce

The [focused tests](../crates/moonframe-core/src/workspace/capture/edit/library/tests.rs)
exercise direct, dynamic and transitive imports, changed membership,
insufficient grants, stale peers, sleeping instances and remounts.
The timing test also verifies that no views ran or effects appeared.

```sh
cargo test --locked -p moonframe-core --lib -- workspace::capture::edit::library::tests::
cargo test --locked --release -p moonframe-core --lib -- \
  workspace::capture::edit::library::tests::discovery_cost --ignored --exact --nocapture --test-threads=1
cargo test --locked -p moonframe-providers --lib -- \
  shared_source_requires_every_current_consumer_and_checks_again_at_publish
```

The CSV keeps the rows after the `component_discovery,` prefix. Both
elapsed columns store the full batch time in nanoseconds.
