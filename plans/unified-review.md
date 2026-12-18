# Inspect a second row while the first stays open

In [Live Studio](../examples/live-studio/README.md#inspect-another-thread-while-writing),
open **Map legend** in Inbox and write a reply. Choose **Inspect row** and
click **Friday release**. The header names both rows. Why and the checked
sample now refer to Friday release and its **09:35** timestamp. Map legend
remains selected and its reply stays editable. Applying a change affects
the shared row component, so both threads get the layout. Undo restores
the previous source and keeps the latest draft.

## What the shell trusts

The [header button](../examples/live-studio/main.luau#L328) uses the
dedicated `inspect-layout` command agreed during integration. The ordinary
`inspect` route can save a developer report containing private state.
Studio needs only the verified row. The command button has no select
message or semantic action.

The shell accepts a [completion](../examples/live-studio/main.luau#L202)
on the host-only `app/inspect` topic after a start for this shell. The
host checks the revision, owner, unique action and public layout. Luau
checks the asker, owner, completion flags, `studio.select` action and
string ID against the [same visible rows](../examples/live-studio/components/studio-data.luau#L62)
used by the list, including search and folder expansion. No report is
parsed, retained or sent to the provider. The optional model adapter
continues to receive only the request, width and current layout properties.

* `state.id` is the inspector and review target. `state.opened` drives the
  reader, list selection and draft key. Ordinary activation sets both.
  Switching apps restores the open row as the target when visible.
* Escape or a missed hit leaves the existing target and draft alone.
  Rows without a public width decision can still be opened normally.
  Hiding the target through filtering or collapse clears it and expires
  its review. The open reader survives.
* Reinspection consumes an outstanding review. Width and theme controls
  in the playground recheck the candidate with a fresh ticket. On approval
  the [host](../crates/moonframe/examples/live_studio/review.rs#L48) also
  requires an active approval in the shell. Returning to an old row cannot
  resurrect a discarded ticket. The [checked candidate](visible-review.md)
  and write guards still apply.

## Focused verification

| Run | Result |
| --- | --- |
| [Rune example](../scripts/explorer/raw/unified-review/rune.log) | 20 passed |
| [GPUI example](../scripts/explorer/raw/unified-review/gpui.log) | 20 passed |
| [Luau types](../scripts/explorer/raw/unified-review/types-command.log) | Passed |
| [Rune example Clippy](../scripts/explorer/raw/unified-review/clippy.log) | Passed with warnings denied |

The [journey test](../crates/moonframe/examples/live_studio/tests.rs#L519)
uses a real drawn row and its current read revision with
`Workspace::finish_layout_pick`. It checks the exact Why request, the
selected flags, the reader and draft field, rejection without a write,
the checked label on either side of 240 points, approval and a refreshed
undo after typing more. It compares restored source bytes and reopens
the original draft. Each build also runs the 120 sample comparisons.

[Negative cases](../crates/moonframe/examples/live_studio/tests.rs#L590)
cover a stale revision, missing start, wrong asker or owner, unknown IDs,
folders, filtered or collapsed rows, malformed data, cancellation and
replayed approval. Deliberately malformed topic values exercise the
shell's own validation. The two initial type checks caught generic row
and optional title errors. Both [pilots](../scripts/explorer/raw/unified-review/pilot-types.log)
[remain available](../scripts/explorer/raw/unified-review/pilot-types2.log).

These tests use the real local provider and temporary project with
explicit reloads. They start at the host notification boundary. Pointer
geometry and screen captures are separate renderer checks. No independent
human evaluation, native focus or display timing is claimed here.

## Repeat

Run from the checkout with the model adapter unset.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
check_studio() {
  /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- timeout 270 "${@:2}"
}
check_studio types-command just types examples/live-studio
check_studio rune cargo test --locked --offline -j2 -p moonframe-rune --example live_studio -- --nocapture
check_studio gpui cargo test --locked --offline -j2 -p moonframe --no-default-features --features markdown,alacritty,docs,messaging,studio --example live_studio -- --nocapture
check_studio clippy cargo clippy --locked --offline -j2 -p moonframe-rune --example live_studio -- -D warnings
```
