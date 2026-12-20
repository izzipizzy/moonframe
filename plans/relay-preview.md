# Reviewing a shared layout without restoring old work

17 December 2026. A trusted host changed one constant in a disposable copy
of the shipped conversation list. The [provider test](../crates/moonframe-providers/src/window_agent/proposal/module/tests/relay.rs)
replayed three consumers of that file, checked the actual parent of each
timestamp, rejected a stale approval, published the approved edit and
restored the original bytes after a new search and selection.

| Consumer | Original | Isolated candidate and live apply | Fresh inverse and live undo |
| --- | --- | --- | --- |
| 260 pt mount | Inline | Below the name | Inline |
| 280 pt mount | Inline | Inline | Inline |
| 320 pt base | Inline | Inline | Inline |

The base received a synthetic measurement through the sidebar update.
Both mounts received explicit widths. This table records checked trees.
See the [native track](relay-native.md) for renderer observations.

## Reuse the host interface

1. Authorize the full component source and its future uses independently
   of any operation grant. The test host allows exactly the unique local
   declaration of `TIME_BELOW_MINIMUM` to change from 0 to 280. This is
   host policy in the test. The framework has no Relay branch.
2. Discover all loaded consumers with `Workspace::component_consumers`
   using the picked revision and independent grants. Capture each returned
   revision. Call [LocalReview::prepare](../crates/moonframe-providers/src/window_agent/proposal/module.rs)
   with the exact baseline, proposed bytes and owned captures. Retain the
   local half on the window.
3. On a worker, call `job.run_inert(check)`. The predicate sees the
   original and candidate in capture order, before removing interactions.
   Verify the intended change here. The [isolated replay](../crates/moonframe-core/src/workspace/capture/edit/library/job.rs)
   verifies the original draw, interface, input reads, state and props.
   The [projection](../crates/moonframe-core/src/workspace/preview.rs)
   consumes each candidate directly. It keeps row structure, selection,
   classes, width decisions and visible text. No separate template is needed.
4. Wake the window and call `pending.finish(ws, checked)`. The ticket and
   all original consumers must still match. Inspect the private snapshot
   with `preview.inert_view(index)` or move it once into a separate shell
   with `preview.take_inert_workspace(ws, index)`. Transfer checks freshness
   again. Draw at the original pane width. The shell has no VM, source
   roots, stored state or live mounts. It ignores reload and package root
   changes, including launch-time reconciliation. Keep it separate from
   providers, file watchers and client connections.
5. After an explicit decision, call `preview.approve(ws, current_source)`
   on the live workspace with freshly read disk bytes. The decision is
   single use. Read files, publish with `commit_reviewed` and wait for its
   receipt off the UI thread. Confirm reload separately. To undo, repeat
   from discovery with the inverse source and the latest draws. Revoke a
   pending grant by dropping the host ticket.

## Boundaries and evidence

The worker limits this path to 16 consumers and 2,048 nodes across all
projected trees, in addition to existing capture and replay budgets.
It strips messages, pointer and key bindings, menus, clipboard actions,
measurement, scrolling, semantic targets and tooltips. Buttons become
disabled. Simple inputs become static text, which changes header geometry
(the Rune pilot moved the first row up 9 pt). Unsupported nodes reject
the whole preview, including images, mounts and secret fields. Static
previews use the current stylesheet and the replayed module rules.
Changes to the component style catalogue require separate validation.

The host still sees private display text. No new wire method exposes a
tree, source, file path or permission to act. The capture-only client test
checks status and rejected preview, approval and undo requests for leakage.
This exercise uses a scripted host and synthetic provider publications.
It does not demonstrate independent human review, arbitrary source safety,
a new client editing protocol or physical presentation.

[Four focused tests passed](../scripts/explorer/raw/relay-preview/preview-static.log).
Changing only the base from 320 to 310 left the picked revision unchanged
and blocked worker acceptance, transfer and approval. The new review ran
at 320 again. After apply, the test delivered the real search change and
private row action, checked both outgoing provider requests and published
the matching synthetic inputs. The old inverse expired. Fresh undo kept
the query, the selected row and its private click. The static workspace
also survived an attempt to install the live application's source roots.

The [first guard run](../scripts/explorer/raw/relay-preview/preview-guards.log)
failed because the positive fixture used measurement without scrolling.
[Enabling scrolling](../scripts/explorer/raw/relay-preview/preview-guards-recheck.log)
allowed replay to reach the stripping checks. [Clippy](../scripts/explorer/raw/relay-preview/preview-clippy-final.log)
passed for both affected crates. Logs replace local absolute paths.
Reproduce with the repository toolchain and cached dependencies.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked --offline -j2 -p moonframe-providers --lib -- window_agent::proposal::module::tests --test-threads=1 --nocapture
cargo clippy --locked --offline -j2 -p moonframe-core -p moonframe-providers --benches --tests --examples --all-features -- -D warnings
```
