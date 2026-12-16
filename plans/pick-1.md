# Pick identity in core

The [picker](../crates/moonframe-core/src/workspace/capture/picker.rs#L94)
stamps a renderer hit with the armed owner's existing draw token only after
the host opts in with [with_action](../crates/moonframe-core/src/workspace/capture/picker.rs#L71).
An owner-only, unarmed or revoked picker returns no token. Lookup does no
catalog walk or capture.
On completion the single-use picker rechecks the exact owner, input grants,
draw freshness and unique public target. A failed action pick cannot fall
back to an owner-only capture. Ambiguous and unsupported targets both use
the existing `unsupported` capture error.

The disabled palette row deliberately has no local message. After the
catalog query, the picker uses the explanation code's shared node lookup
to verify that exception against the disabled row declaration. A disabled
clipboard or remote button still fails. [Inheritance](../crates/moonframe-core/src/workspace/capture/picker.rs#L12)
stops at independent controls and owner boundaries. Plain labels and icons
can carry the surrounding action.

[ComponentCapture::picked_action](../crates/moonframe-core/src/workspace/capture.rs#L116)
is historical host data. The summary stays unchanged. Private, owner-only
and direct captures have no picked target. Clients still require independent
action permission and a current draw. The renderer supplies the actual hit.
Core cannot establish pixel visibility or whether a person clicked that
location. No native timing or presentation measurements were made here.

## Focused verification

All seven [tests](../crates/moonframe-core/src/workspace/capture/picker.rs#L184)
passed. They exercise the shipped palette and demo, enabled and disabled picks, replay,
private commands, stale draws, foreign instances, cancellation, revocation,
duplicate IDs, unsupported clicks, inheritance boundaries, same-key remount
and input denial.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked -p moonframe-core --lib workspace::capture::picker::tests
```
