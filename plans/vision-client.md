# One client for a picked control

The [client](../crates/moonframe-providers/src/window_agent/client.rs) takes a
synchronous JSON exchange on a private WindowAgent connection. A caller can
inspect the current control before deciding what to ask for. Applying a
change needs only the connection and the requested public wording.

```rust
use moonframe_providers::window_agent::client;

// Each exchange sends a JSON value and returns the corresponding reply.
let proposal = client::propose("Show file sizes from 220 points", &mut send)?;
let explanation = &proposal.explanation;
let receipt = proposal.outcome(&mut send)?;

// After a separate host approval, publication, reload and another pick,
// the host can offer the exact inverse on a new connection.
let inverse = client::undo(&mut fresh_send)?;
let undo_receipt = inverse.outcome(&mut fresh_send)?;
```

Use `client::inspect(&mut send)?` for a read-only visit. It returns the
description, current pick status, public target and explanation. For a
declared layout decision, read `explanation["declared"]["layout"]`. An
absent declaration leaves the cause unknown. Run a blocking exchange
on a worker. On transport failure return a JSON error such as
`{"error":{"code":"disconnected"}}`.

## Try a second application

The [example](../crates/moonframe-providers/examples/window_client.rs) uses a
[scripted headless host](../crates/moonframe-providers/examples/window_client/host.rs)
and the existing Luau job card in a temporary app. Run on macOS or Linux.
The first command prints the offer without spending it. The second picks a
choice by description, follows the proposal, submits a job, then asks a
fresh session to undo the label change. The host checks the exact original
source and a pending count of one after reload.

```sh
cargo run --locked --offline -p moonframe-providers --example window_client
cargo run --locked --offline -p moonframe-providers --example window_client -- 'Describe submission for a later time'
```

The [recorded output](../scripts/explorer/raw/vision-client/job-card.jsonl)
shows queue, write and load for each direction. The host runs isolated
component replay and checks each consumer before approving. The client
receives no source, private label or approval handle.

## What the client verifies

- Discovery checks the advertised request shapes. The client gets the
  owner, action, ID and revision from the pick, then asks for an explanation
  on that revision. It never invokes a control.
- Apply needs one matching description in the complete public choice map.
  Matching ignores outer whitespace and ASCII case. Keys, partial phrases
  and unlabeled choices convey no intent. Only the opaque key crosses the
  connection. Undo needs a host-granted undo offer on a fresh pick.
- Each outcome read uses the original connection, proposal and revision.
  A queued or written receipt leaves the result unverified. On load, apply
  checks the exact site, key and public wording. Both directions query the
  target again and check the loaded revision. Undo relies on the host's
  retained inverse. Neither direction proves physical presentation.
- Inspect the returned state for `denied`, `conflict`, `superseded` and
  `load_failed`. A stale pick or receipt returns an error. A lost reply can
  leave a write in progress. Never repeat a proposal automatically.

The [session tests](../crates/moonframe-providers/tests/window_client.rs)
swap opaque keys, remove descriptions and inspection, duplicate a target
and advance the app between requests. The example tests cover both label
choices and an update between a loaded receipt and its live query.

```sh
cargo test --locked --offline -p moonframe-providers --lib window_agent::client::
cargo test --locked --offline -p moonframe-providers --test window_client --example window_client
```
