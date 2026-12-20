# Offering one layout change on a private row

On 17 December 2026 two fresh clients requested an edit and its inverse
on the shipped Relay sidebar in a disposable project. Neither received
a row identifier or permission to open a conversation. The
[recorded discovery replies](../scripts/explorer/raw/relay-offer/offer-final.log)
show the public choice and width decision in each direction.

| Pick at 260 pt | Public decision | Offer | Verified result |
| --- | --- | --- | --- |
| Original | 260 ≥ 0, inline | Move time below the name under 280 points | Time below the name |
| After search and selection | 260 < 280, below | Undo, restore 0 | Inline again, query and new selection retained |

## What the host grants

The host supplies the complete trusted component, a unique decimal local
constant, its expected value, one replacement and public wording.
[LayoutSession::open](../crates/moonframe-providers/src/window_agent/proposal/layout.rs)
requires the live row reference, owner and draw revision from a trusted
pick. It checks membership by reference under stack ancestors. It requires
a public numeric width decision, no semantic action on the row, a branch
change at the picked width and capture grants for every loaded consumer.
The 280 and 320 pt controls cannot request the change from their own picks.
They still participate in review of the shared edit.

Only the host holds the session. Give the returned `AgentClient` to a
worker and drain requests on the host's wake queue. The existing
[generic client](../crates/moonframe-providers/src/window_agent/client.rs)
calls `propose(intent, exchange)` or `undo(exchange)`. The dedicated
`picked_layout` scope advertises `action_permission = "none"`. On this
connection there is one offer. The client matches the complete public
wording locally, then sends only the advertised method and revision.
The reply contains an opaque receipt. Action-based sessions still require
their existing discovery and inspection permissions.

## What approval checks

The [host review](../crates/moonframe-providers/src/window_agent/proposal/layout/review.rs)
rechecks the captured revisions and source. The worker runs the
[actual inert preview](relay-preview.md) and verifies a change in the
picked predicate with the same width, declaration and private action.
The host checks every candidate pair and can reject the job. The client
cannot approve, send source or request the private tree. A disconnected
client cancels a pending decision. After explicit approval the host can
finish recording the write and load even if the client leaves.

Call `written` after successful conditional publication. Call `loaded`
after reload. It checks every consumer, the exact loaded component, the
picked owner's lifetime and the expected transition at the original
position. Only a successful apply load produces an inverse. Reopen with a
fresh pick and grants in the same owner. The new row can differ after
filtering. The inverse uses the current state. The client checks the
receipt and the new revision on its own connection.

## Evidence and limits

The [five provider tests](../crates/moonframe-providers/src/window_agent/proposal/module/tests/relay/offer.rs)
use synthetic conversations and real Luau, private message dispatch,
worker replay, source publication and reload. They also cover identical
foreign and copied rows, missing grants, stale picks and peers, wrong
intent, extra arguments, repeat requests, worker rejection, disconnect
and a competing save between publication and reload. The exchange checks
both directions for private fixture values and source metadata.

The host still resolves the visible hit and chooses the source site.
This is a scripted review of a declared numeric choice. It cannot infer
arbitrary edits, prove unseen behavior or attest display presentation.
The inverse is private to the live process. The provider test runs the
bounded connection synchronously between host turns. Blocking file work
and worker waits belong outside window callbacks.

The [first test build](../scripts/explorer/raw/relay-offer/offer-pilot.log)
caught borrowed temporaries in the refusal fixture. Annotating the
closure arguments fixed it. The [final run](../scripts/explorer/raw/relay-offer/offer-final.log)
passed all 20 focused tests, including the existing action threshold
checks. [Provider Clippy](../scripts/explorer/raw/relay-offer/offer-clippy-final.log)
passed with warnings denied.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked --offline -j2 -p moonframe-providers --lib -- window_agent::proposal::module::tests window_agent::client::tests window_agent::tests::threshold --test-threads=1 --nocapture
cargo clippy --locked --offline -j2 -p moonframe-providers --lib --tests --all-features -- -D warnings
```
