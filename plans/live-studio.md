# A live layout change with a way back

On 17 December 2026 the [interactive example](../examples/live-studio/README.md)
completed the [file size story](../docs/philosophy.md) and the equivalent
message time change. A person can make the request, review the program
and decide in the window. There is no second terminal to drive decisions.

The [earlier test](vision.md) picked a row in the shipped Explorer and
changed a breakpoint. Studio adds a structural change. The narrow case
now returns a column containing both the title and the detail. The wide
case still returns an inline row. This example supplies two small Luau
apps with synthetic data, one inspector and one review path. No production
app, renderer, registry, dependency pin or user profile changed.

The [checked preview](visible-review.md) replaced the first playground
implementation below. See the [pointer journey and frames](visible-studio.md)
for what the revised window showed.

## Where the work happens

* The [shell](../examples/live-studio/main.luau) owns navigation, drafts,
  per-app filters and the conversation. The row declares a semantic action
  and shares an evaluated width decision with the inspector. Selection
  here is a normal click in these apps. It does not require an external
  agent, OS accessibility access or a global element picker.
* The [worker](../crates/moonframe/examples/live_studio/host.rs) accepts
  only the trusted shell's requests. The [window callback](../crates/moonframe/examples/live_studio/review.rs)
  checks the current pick, reads the public decision with `explain_row`
  and captures the current shell through the existing local host queue.
  It checks the actual comparison for width-dependent layouts. A hidden,
  ambiguous or stale target fails closed.
* [Five checked properties](../crates/moonframe/examples/live_studio/edit.rs)
  generate the whole stateless component. The host chooses the filename
  and computes the patch. The local vocabulary works offline.
  A [trusted executable](../crates/moonframe/examples/live_studio/edit/model.md)
  can optionally suggest properties from the request, width and current
  properties. No model service was contacted during validation.
* On the worker, `LocalReview` runs the actual old and new Luau in
  isolation. The host checks that the selectable rows retain their
  identities, selections and click messages. The first playground
  drew the original component and a separate rendering of the candidate
  properties. The current playground receives the checked label instead.
  It never evaluates source supplied in a reply.
  The [matrix test](../crates/moonframe/examples/live_studio/matrix.rs)
  compares both typed subtrees after removing line numbers and sample keys.
* Reviewing a diff changes the shell itself. Approval consumes a single
  ticket bound to app, row, width and original program. It repeats replay
  with the exact proposed source and fresh inputs, then calls
  `commit_reviewed` in a private project. A write receipt precedes hot
  reload. The visible left pane verifies the result. Undo uses the same
  review procedure, regenerating source from the previous properties.
  It keeps up to 32 previous layouts per app and saves no state snapshots.

## Reproduce

From the checkout, use the [interactive steps](../examples/live-studio/README.md)
or run these focused checks with the local model adapter unset.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked --offline -p moonframe --no-default-features \
  --features markdown,alacritty,docs,messaging,studio --example live_studio -- --nocapture
cargo test --locked --offline -p moonframe-rune --example live_studio -- --nocapture
just types examples/live-studio
```

Both builds passed the same 15 tests apiece. Each matrix covers two
apps, six layouts, five widths and two sample themes (120 pairs).
The [session tests](../crates/moonframe/examples/live_studio/tests.rs)
drive real shell actions, provider dispatch, isolated replay and source
writes. They explicitly reload the workspace and verify both files
return byte for byte, both folders remain open, `docs/notes.txt` stays
selected and the Inbox draft survives. Rejection, a reused decision, a
changed live width, a collapsed target and a competing disk edit all
prevent a write. Both launches passed `--no-user --check`. Workspace
Clippy with all features, format, sorting and size checks also passed.

For a rendered replay on Rune, use a fresh output name per capture.

```sh
MOONFRAME_CAPTURE_DELAY=100 cargo run --locked --offline -p moonframe-rune \
  --example live_studio -- --no-user --snap /tmp/studio-review.png \
  --size 1280x840 --scale 1 --script examples/live-studio/replay/explorer.json --at 6.5
```

| Input script | Virtual seconds | Observed result |
| --- | ---: | --- |
| [Explorer](../examples/live-studio/replay/explorer.json) | 6.5 | Typed request, side-by-side sample and source diff at 239 pt. |
| Explorer | 28 | Approved, opened docs, picked notes.txt and undid. Size hidden, selection retained. |
| [Inbox](../examples/live-studio/replay/inbox.json) | 24 | Time hidden again, typed reply remains in the thread. |

The offscreen runs used Rune pointer and text events with real workers
and source watching on macOS. Times are virtual script positions.
Worker and filesystem delivery use wall time, so an overloaded machine
may need wider event spacing. In one debug run the two suites logged
8.35–11.41 ms from queuing a successful preview to applying its reply
in the test workspace. This includes worker replay and scheduling,
excludes frame presentation and is not a rendering benchmark. Rune
also logged a slow startup poll in debug. No foreground performance,
GPUI pointer delivery, accessibility or model quality claim follows
from these runs.

The remaining framework question is how an arbitrary existing component
can declare a safe editable surface and provide an authoritative preview
without maintaining a second rendering of those rules. This example
deliberately limits editing to the two generated label components.
It does not offer arbitrary Luau generation, persistent project edits,
cross-process undo or a general-purpose inspector for other apps.

## Adapter recheck

On 17 December the Explorer journey passed again on both hosts.
The Rune Studio suite failed on the first four-byte echo. The optional
Unix [adapter](../crates/moonframe/examples/live_studio/edit/model.rs#L149)
set a read deadline for each chunk. On macOS a quick exit could make
that socket option return EINVAL even while a reply waited in the socket.

In a standalone Rust probe we extracted the same exchange routine and
logged the failing operation. We launched `/bin/cat` 300 times per version,
alternating `abc\n` and 4,096 bytes of value 1 with a two-second deadline.
The original lost ten replies. The revision lost zero. On InvalidInput
it drains ready bytes in nonblocking mode. It still requires EOF,
a successful exit, the response limit and validation before review.
The regression test closes the peer with four bytes queued before the
first read. Both example suites passed all 16 tests after the correction.
[Failure indices and test receipts](../scripts/explorer/raw/live/studio-adapter-v1.log)
include the initial failure. No model service was used.
