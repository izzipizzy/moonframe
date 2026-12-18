# A fresh client can request a reason prefix

The [host](../crates/moonframe-providers/src/window_agent/actions/prefix.rs#L39)
calls `with_prefix_proposals(name, before, PrefixMode::Apply)` with the
trusted component name and loaded source. It also grants action discovery
and inspection before installation. Read suffices. The host keeps the
one-item receiver. A fresh session for undo takes
`PrefixMode::Undo(undo)` from an approved, successfully applied edit and
requires the matching name and applied bytes.

The [client](../crates/moonframe/src/e2e/palette_client.rs#L5) starts with
`describe`, checks `status`, then uses `picked` to populate the target and
revision in `explain`. It uses `declared.reason_display.key` to find the
method, intent, mode and constraints in the description. Only the authorized
direction appears.

| Method | Fields besides method |
| --- | --- |
| `propose_prefix` | owner, revision, action, id, prefix |
| `propose_prefix_undo` | owner, revision, action, id |

The prefix is 1–48 ASCII letters, digits, spaces, hyphens or colons with at
least one letter. It affects nonempty disabled reasons across the component,
including private rows. Their values stay private. Only a current, disabled
public pick with a verified reason display site qualifies.

`{"proposed":true}` means the host received one suggestion. The offer is
spent. The request handler uses an in-memory candidate and a nonblocking
send. Host preview, peer checks, approval and publication remain separate.
The client receives no patch, path, approval token or write operation.

## Verification

All 19 focused tests passed, including five [prefix tests](../crates/moonframe-providers/src/window_agent/tests/prefix.rs#L98).
The shared client found Run B without prior identifiers. The test host
previewed and approved each direction in the disposable production palette
project. It checked “Unavailable: Save first” at `run`, “Unavailable: Needs
sync” after flipping and filtering to `ru`, then “Needs sync” on undo with
the same focused input and disabled B. Original source bytes matched. The
tests also rejected mismatched and stale targets, missing grants, a missing
reason, unsafe literals, mode swaps and a dropped receiver.

These tests use the private AgentClient channel, core picker, field messages
and explicit reload. Native hit testing, physical keys, watcher publication
and frame timing are outside this check.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked -p moonframe-providers --lib -- window_agent::tests::prefix window_agent::tests::picked window_agent::tests::save::proposals
```
