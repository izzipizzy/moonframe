# Reviewing a proposal from a fresh process

15 December 2026. Can a second process choose a small Luau edit without
receiving the source, an action identifier or a replacement string? The
[review example](../crates/moonframe-docs/examples/review_hint.rs) gives a
new process a task and private pipes. The parent retains the trusted
selection, review prompt and output path. This is a headless example.

## Try it

Choose a new output filename. Run from the checkout with the built-in
DevTools available.

```sh
cargo run --locked -p moonframe-docs --example review_hint -- ./hint.patch
```

The parent displays the proposed change. Type `approve` to keep the
patch. Enter, EOF or any other input discards it. The command never
applies the patch. An existing destination causes an error, even after
approval. To check a retained patch against the checkout, run
`git apply --check ./hint.patch`.

## Who decides what

1. The parent opens the real DevTools Source tab on a disposable shell,
   supplies the pick and grants action reads, inspection and a single
   [hint proposal](reviewed-edits.md). The host nominates the action
   and one unique hint. It supplies no replacement source.
2. The [child](../crates/moonframe-docs/examples/review_hint/peer.rs)
   discovers the picked catalog and explains supported, unambiguous
   disabled items at the catalog revision. Its task is to emphasize
   guidance for a control that can write and reload. It requires exactly
   one eligible match and prefers semibold over bold. The child sends
   a token from the offered choices. It cannot supply Luau or approve
   a change through this protocol.
3. The framework compares the replayed views before the parent shows the
   diff. This example accepts only a single changed source line. The parent
   reads its decision from a different stream than the child's messages.
   When approving, it checks the current source, drains the window decision
   and checks the original bytes again before exporting the reviewed patch.
4. Only the parent can choose where the patch goes. The in-memory patch
   requires an exact source match. An exported unified diff contains
   context lines and loses that full-file guard. Any later automated write
   still needs a fresh conflict check at commit time.

## Run notes

In the two-process run the child chose semibold for the shortcut hint.
Replay reported one style change. The parent discarded the proposal on
both rejection and EOF. With explicit test input it wrote a patch that
passed a dry run against the working tree. Repeating approval to the same
filename left the first patch intact. The module bytes stayed identical
in all four cases.

This measures a deterministic client with a known goal. It does not
establish that a model can find an arbitrary change site. The child is a
normal local executable under the developer's account. The protocol
limits its access through the host, without providing OS isolation.

## Follow the receipt to the tree

To try a real write, use a **disposable copy** on macOS or Linux. The
parent copies DevTools to a new temporary project and checks that the
workspace loaded that exact copy. The normal filename mode above still
only exports a patch.

```sh
cargo run --locked -p moonframe-docs --example review_hint -- --trial
```

Type `approve` after inspecting the diff. Only the parent can consume
the in-memory approval. The peer exits before the [worker](patch-commit.md)
starts. The [trial](../crates/moonframe-docs/examples/review_hint/trial.rs)
checks the receipt, waits for a real notification, runs a full reload and
checks the loaded path, exact file and hint weight in the resulting tree.
Two other flags deliberately race the host with another save.

| Flag | Receipt | First reloaded hint |
| --- | --- | --- |
| `--trial` | Published | Semibold |
| `--trial-conflict` | Conflict after approval | Bold |
| `--trial-replaced` | Published, then replaced | Bold |

A successful receipt can coexist with a different visible result. The
notification can precede the receipt and multiple writes can share one
notification. Only the bytes and tree identify what the reload consumed.
This headless example stops at the semantic tree. A native frame and a
displayed pixel are distinct endpoints.

For an automated regression run with scripted approval of these temporary
edits, build the debug example and run the [driver](../scripts/explorer/review_trial.py).
It checks rejection, EOF and unchanged checkout bytes as well.

```sh
cargo build --locked -p moonframe-docs --example review_hint
uv --no-config run --no-project python -B scripts/explorer/review_trial.py target/debug/examples/review_hint --repeats 5
```

All [15 trials](../scripts/explorer/raw/live/review-commit.csv) matched.
Times are cumulative microseconds from immediately before submission
(or the competing write in the conflict arm). In the ordinary approval
case the median receipt arrived at 0.836 ms, notification at 11.487 ms
and reload returned at 156.772 ms. These are unoptimized macOS timings.
The changed file belongs to a mod, outside the [shell optimization](incremental-reload.md).
