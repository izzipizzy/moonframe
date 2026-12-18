# A second use of inert preview

A second agent used the public host API on the shipped
[Accordion demo](../app/components/demos/accordion.luau). This is a
scripted adoption test. No person reviewed the change, and the test
does not draw a window or exercise a remote client.

The [standalone test](../crates/moonframe-providers/tests/relay_transfer.rs#L160)
copies the demo unchanged into a disposable project with its three
components. The trusted edit changes [divider height](../app/components/accordion.luau#L79)
from 1 to 3 points. The shell alone consumes the component. Its capture
grant has no provider inputs.

1. Capture the current shell revision and call `LocalReview::prepare`.
   On a worker, `ComponentJob::run_inert` compares the complete original
   and candidate trees after allowing only the divider height difference.
   The worker projects the real candidate. There is no preview template.
2. Call `finish` and move the result into a separate shell with
   `take_inert_workspace`. Its dividers measure 3 in the checked tree.
   It has no state, active clicks or spinning icon. The live view still
   has 1-point dividers, five private clicks and a spinning checks icon.
3. Approve against current disk bytes, publish with `commit_reviewed`
   and reload. Prepare an inverse. Dispatch the live messages attached
   to **Many open** and **Files changed**. The old inverse now fails
   with `CaptureError::Stale`.
4. Capture again and review the inverse with both sections open.
   After approval and reload, the source matches the original byte for
   byte. The complete shell state matches the state after those clicks.
   Both Checks and Files changed still show their contents.

**Transfer boundary.** [Explorer's threshold](../app/mods/explorer/main.luau#L16)
belongs to a mod. [LocalReview](../crates/moonframe-providers/src/window_agent/proposal/module.rs#L295)
reviews shared components. Explorer also uses a lazy list outside the
[passive projection](../crates/moonframe-core/src/workspace/preview.rs#L68).
Accordion exercises the requested component path without changing either
API. A host still supplies trusted source, grants and an acceptance check.

On macOS or Linux run the following from the repository root.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked --offline -j2 -p moonframe-providers --test relay_transfer -- --nocapture
```

The [initial run](../scripts/explorer/raw/relay-transfer/pilot.log) passed.
An [intermediate rebuild](../scripts/explorer/raw/relay-transfer/accordion.log)
and [Clippy attempt](../scripts/explorer/raw/relay-transfer/clippy.log)
hit a concurrently registered provider module before its file existed.
Once it landed, both the [repeat](../scripts/explorer/raw/relay-transfer/repeat.log)
and [focused Clippy check](../scripts/explorer/raw/relay-transfer/lint.log) passed.
