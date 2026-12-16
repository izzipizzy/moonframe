# Public projection over both action protocols

A client can ask the [headless example](../crates/moonframe-docs/examples/actions.rs#L89)
or the [private window agent](../crates/moonframe-providers/src/window_agent/actions.rs#L146)
for the same built public actions. Send one JSON object per line.

1. Send `{"method":"describe"}`. Look for the three-field `projection` entry
   in `requests`. Read `projection.permission`, `projection.availability` and
   `projection.schema`. The window's top-level permission concerns capture
   and editing. It grants no access to actions by itself.
2. Headless clients choose a listed owner and send
   `{"method":"actions","owner":"explorer"}`. On a window, wait for a ready
   pick and use `{"method":"actions"}` only if that exact shape is advertised.
   Inspection alone allows reads with a known owner and keeps discovery off.
3. Copy the catalog's owner and revision into
   `{"method":"projection","owner":"explorer","revision":"<current token>"}`.
   On `stale`, refresh the catalog. A remounted instance needs a new pick
   in a new session.

Both adapters return [core v1](../crates/moonframe-core/src/view_access/projection.rs)
directly. Coverage is limited to built public controls for the authorized
owner. Parent indices refer only to this response. Visibility, private
labels, source and dispatch payloads are outside this contract. A control
can be available to an operator even when the reader only has read access.
Dispatch still checks the live revision, grant and control. Projection
does not subscribe, consume pending changes, run a view or request a frame.

Existing requests and catalog shapes stay valid. Discovery adds fields, so
a byte comparison with archived `describe` replies will differ. The private
stream keeps the ordinary 4 KiB request limit for projection. Only the
existing four-to-six-field targeted requests can use 32 KiB.

## Focused checks

- [Headless and private JSON Lines](../crates/moonframe-docs/examples/actions/tests.rs#L475)
  exercise the same Explorer draw, compare the discovered schema and full
  projection, and reject an unauthorized owner. Headless tests also reject
  extra authority and a revision invalidated by a real click.
- [Private channel tests](../crates/moonframe-providers/src/window_agent/tests/actions.rs#L415)
  exercise the Inbox selection change, stale and refreshed projections,
  preservation of a pending subscription update, missing grants, a changed
  input grant, empty public actions, remount and release.

These checks exercise the shared WindowAgent used by GPUI and Rune. Native
rendering and timing are separate checks.

Both runs passed on 15 December 2026 with debug info and incremental builds disabled.

| Command | Passed |
| --- | ---: |
| `cargo test --locked -p moonframe-docs --example actions` | 11 |
| `cargo test --locked -p moonframe-providers --lib -- window_agent::tests::actions window_agent::transport` | 19 |
