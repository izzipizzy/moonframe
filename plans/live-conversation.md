# Hiding drafts in a live conversation list

Run both [Explorer](live-development.md) and the conversation experiment
from the repository root. The original Explorer fields stay at the top
level. The second result is under `conversation`.

```sh
just live-edit
cargo test --locked -p moonframe-docs --example live_edit
```

The edit changes one expression in a private copy of
[conversation-list.luau](../app/components/conversation-list.luau).
Replace `preview = "Draft: " .. preview` with `preview = "Unsent draft"`.
The inbox should indicate that a draft exists without displaying its text.
The message remains in the input. This is a display change only.

## What ran

Two mounted owners use the real component and its avatar and count bubble dependencies
from temporary roots. Both have conversations `a` and `b`. Each reads its
own synthetic topic. With an explicit operating grant the example discovers
and invokes `inbox.open` on left/a and right/b. It verifies the exact sender,
destination and message in the outbox, then discards the requests. Each
fresh workspace repeats those clicks. Neither reload sends another request.

Developer inspection is separate. The selected left row declared
`conversation-list-row`. Its owner read `left` and last drew successfully
after a message reached update. The row's source line was null. The example
allows private class and read names for this fixture and removes the temporary
module path. The edit site comes from a unique source match. The trace cannot
identify the expression responsible for the text.

The [shared helper](../crates/moonframe-docs/examples/live_edit.rs) compares
the running result with a fresh baseline, then checks a candidate in another
workspace. It stages each replacement, checks the expected file contents
before applying and undoing, and calls `Workspace::reload` on the same live
workspace. Both old action revisions must be stale. Before any new input,
the [conversation checks](../crates/moonframe-docs/examples/live_edit/conversation.rs)
verify both selections, both pairs of semantic targets and all four snippets.
The preview matched apply and undo restored the original snippets and bytes.

This JSON excerpt comes from `just live-edit | jq '.conversation | {selected_by_owner, effects:.intercepted.live, before:.snippets.before, applied:.snippets.applied}'`.

```json
{
  "selected_by_owner": {"left":"a","right":"b"},
  "effects": [
    {"message":{"open":"a"},"sender":"left","target":"left"},
    {"message":{"open":"b"},"sender":"right","target":"right"}
  ],
  "before": {"left":["Draft: Meet at nine","You: On my way"],"right":["Bring lunch","You: See you"]},
  "applied": {"left":["Unsent draft","You: On my way"],"right":["Bring lunch","You: See you"]}
}
```

## What failed and what changed

- The first build stopped in concurrent core work on `action_lifetime`.
  Four of five tests passed on the first runnable attempt. The benchmark inbox
  owner initialized an empty table on every load and lost the selection.
  A new [21-line owner](../crates/moonframe-docs/examples/live_edit/owner.luau)
  accepts previous state. All five then passed. Existing inbox sources
  and the shipped component stayed unchanged.
- A sixth test gave only the live draft a `mine` flag. The original view
  ignores it for drafts, so both baselines still matched. One candidate
  displayed different text, another raised a Luau error only on live reload.
  The first run reported `stale` instead of the draw error because the failed
  owner had no usable action catalog. The helper now defers reporting those errors
  until undo has restored the file and view, then reports the draw error
  first. All six tests passed, including broken and ineffective previews
  and a divergent file that the helper refused to overwrite.
- The original 196-line Explorer example became 560 lines across the shared
  driver, two scenarios, tests and Luau owner. The first runnable version
  had 457 lines. These counts include formatting and moved code. Token cost,
  reload latency and allocations were unmeasured.

This runs real core dispatch, Luau, view construction and reload. Host data
and Explorer widths are supplied directly. No provider, GPUI or Rune window
runs here. The checks cover the sampled nodes, leaving pixels, scrolling,
focus and presentation unmeasured. The temporary roots have a single writer.
A file could change between comparison and replacement in a shared editor.
Undo cannot reverse external effects or arbitrary state migrations.

## Follow-up with captured inputs

The [capture experiment](live-capture.md#a-failure-we-now-catch-before-writing)
now catches both live-only draft failures before a write. A separate
migration failure still exercises undo after a failed live reload.
