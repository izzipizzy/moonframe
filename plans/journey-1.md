# Verify the source behind a pick

[ComponentCapture::check_picked_component](../crates/moonframe-core/src/workspace/capture/edit/picked.rs#L11)
checks one request against the host's trusted component name, exact source
bytes and current capture grant. The saved action and revision must match.
The existing draw review rechecks the instance lifetime, inputs, state,
props, list windows and tree. The mounted component must still have the
same name and source path. Both the saved and live libraries must match
the trusted bytes. The result contains no source, path or new authority.

The check runs only on request. It covers one stateful instance in an
unscoped workspace. The host still checks action permission and edit
eligibility, reviews every consumer and verifies fresh disk bytes before
publication. A changed draw requires a fresh pick even for undo.

All four [core tests](../crates/moonframe-core/src/workspace/capture/edit/picked.rs#L116)
passed. They use the shipped palette with the authoring parent and a
two-instance variant. Disabled Run B passed after the temporary project
was removed, without another draw. A direct capture, changed action or
ID, importer, sibling grant, revoked input, foreign workspace, old pick
after `flip` and a one-newline source mismatch failed. Fresh picks passed
with the corresponding trusted source. These checks exercise core only.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked --offline -p moonframe-core --lib workspace::capture::edit::picked::tests
```
