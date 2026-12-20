# Reviewing a shared stateful component

A shared-file review now covers the parent that imports a component and
each mounted VM that uses it. The [discovery scan](../crates/moonframe-core/src/workspace/capture/edit/library.rs#L27)
already visited both. A mod-source requirement excluded the stateful
instances. [Freshness checks](../crates/moonframe-core/src/workspace/capture/edit.rs#L128)
now work for both kinds, while in-place mod replacement still requires
mod source.

The trusted host supplies the complete proposed file and grants for each
owner. [Preview](../crates/moonframe-core/src/workspace/capture/edit/library.rs#L119)
first checks membership and authority, then verifies each original draw
by replay. It [replaces one source in memory](../crates/moonframe-core/src/component.rs#L75)
and renders each consumer in a fresh VM with that consumer's state,
props, app inputs and list windows. Invalid code, a changed interface
or read set, and mutations of captured state or props fail closed.
Trees and code stay private to the host. There is no new client operation,
watcher, timer or work on an ordinary draw.

[ComponentReview::preview](../crates/moonframe-providers/src/window_agent/proposal/module.rs#L93)
binds the proposed bytes and original captures to one approval. The host
checks the private trees and authorizes the entire source. Approval
rescans membership and checks the same draws and fresh disk bytes.
The previous direct approval route rejects stateful evidence. Leaving
out the child also fails. The real commit_reviewed worker checks the
destination and displaced bytes. Live input freshness is checked at
approval, not again in the filesystem worker.

## Checks

- The [core test](../crates/moonframe-core/src/workspace/capture/edit/library/tests.rs#L352)
  deletes the project before preview. Two counters still render distinct
  props, state and a granted app value through a shared helper. Changing
  only the other counter leaves the pick current and rejects approval.
- The [provider tests](../crates/moonframe-providers/tests/palette_review.rs)
  repeat the race with two palettes. Typing in the peer after preview
  returns stale at approval and leaves the file unchanged. A separate
  single-overlay test runs both archived submissions through the
  [shared driver](../crates/moonframe/src/e2e/palette_review.rs#L41).
  Each apply and undo starts with a fresh read of disabled B and captures
  both shell and child. The test waits up to five seconds for each worker
  and calls reload explicitly.
- With query `run`, Down targets B and submitting B sends nothing.
  Apply shows “Local · Unavailable: Save first”. Reordering preserves
  B by ID with stored index 2. Typing `ru` selects the first match, now B,
  at index 1. The reason becomes “Local · Unavailable: Needs sync”.
  Undo restores “Needs sync” with the current input. Down and Return
  deliver A once.

These are functional checks with known action and owner IDs. The host
must separately trust the full source, including initialization, future
uses and updates. Preview skips init and does not establish that all
future behavior is unchanged. Scoped projects and unsupported captures
still fail closed. Synchronous review and bounded waits here are for
tests. Native focus, watcher frames and presentation are separate host
observations. No timing samples were collected.

Run from the repository root. Six core checks passed with the manual
benchmark ignored. Both integration tests and the existing mod-only
publication regression passed.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked --offline -p moonframe-core --lib workspace::capture::edit::library::tests
cargo test --locked --offline -p moonframe-providers --test palette_review
cargo test --locked --offline -p moonframe-providers --lib shared_source_requires_every_current_consumer_and_checks_again_at_publish
```
