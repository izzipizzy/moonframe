# A live edit across three framework APIs

December 15, 2026. The test case is a framed Explorer showing one selected
file. Hide the size label when its pane is narrower than 240 logical points,
even when the window is wide. Keep selection, keyboard control and list
position. A useful framework should let a developer prove the result and
back out the change without restarting the running owner.

## Try the complete loop

Run `just live-edit` from the repository root. It prints JSON or exits with
an error. The example builds two private roots with the checked-in Luau,
file icon, stylesheet and a synthetic 12,000-byte file. There are no provider
processes or editor windows. Only the temporary copies are written.

1. [Operate](live-actions.md). Discover the mounted owner's
   `explorer.select` target for `/sample/main.rs` and dispatch its declared
   click. Keep the target and discard the revision after the draw.
2. [Explain](live-explain.md). Inspect the selected row with tracing enabled.
   Check the drawn classes and source line. Owner reads tell us where to
   look. They cannot prove which expression made a label visible.
3. [Modify](live-width.md). Start from a copy with a zero-point threshold,
   which shows every available size. Try the checked-in threshold in a
   second workspace with the same file and interaction. Verify the drawn
   text at three widths before touching the first copy.
4. Compare source, write, reload and read the selected row immediately.
   Reject the previous action revision. Repeat in reverse and require
   the original visibility at all widths. A separate test rejects a broken
   preview and a divergent starting file.

The single-expression baseline isolates the rule. It already includes
measurement support. For native before/after costs and images the baseline
is the earlier Explorer from `8a0941ac`, which had no pane measurement.

| Size label | 239 pt | 240 pt | 241 pt |
| --- | --- | --- | --- |
| Before | visible | visible | visible |
| Isolated preview | hidden | visible | visible |
| Reload | hidden | visible | visible |
| Undo | visible | visible | visible |

The example supplies width messages directly. A passing run proves the
Luau rule and state transfer. Separate native tests resize a pane in a
fixed window. Both hosts can show the prior result on the first frame
because layout reports the allocation after building the view. Check the
settled result and count additional views while idle.

## Evidence from this run

The [joint result](../scripts/explorer/raw/live/live-edit.json) recorded
`tree-row`, `tree-selected` and the `files` read. Both stale invocations
failed. The live workspace queued three provider requests (initial load,
apply, undo), the preview queued one, and none left the process. The
[sidebar recording](../scripts/explorer/raw/live/explain.json) replayed
byte for byte in a fresh workspace. Replay checks source fingerprints and
will reject this recording after a source change.

```sh
just explorer explain-replay scripts/explorer/raw/live/explain.json
cargo test --locked -p moonframe-core --lib -- view_access workspace::explain
cargo test --locked -p moonframe-docs --example actions --example explorer --example live_edit
cargo test --locked -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging -- view_access e2e::explorer
cargo test --locked -p moonframe-rune --lib -- tests::explorer
```

The four test commands passed 15, 14, 7 and 5 tests respectively. The
[resize benchmark](live-width.md) ran separately. Across two headless
frames on Rune, the extra work from reporting every point mostly disappeared
above the threshold after capping the strip. The cost of crossing remained
visible, with median time rising from 6.78 to 12.65 ms in a debug build.
The capture shows the settled state. Neither this timing nor the capture
establishes a presentation latency.

## Scope and next decision

This proves one scripted change. Source and fixture are chosen in code.
There is no general patch endpoint, no edit of a person's live app and no
atomic compare-and-swap across processes. A real editor needs conflict
handling, effect policy, and recovery if a live reload fails after a good
preview. Keep operating grants separate from inspecting or changing source.
Action IDs can themselves contain private paths.

Next, repeat the same loop on an unrelated mounted component with a different
data source. Compare live and isolated output before editing. Carry actual
host bounds into the explanation, measure how long old content remains after
a resize, then decide whether the shared API needs a layout primitive. Both
hosts already expose the hooks for this experiment. No upstream patch is
required for this slice.

## Second application and follow-up

The [conversation experiment](live-conversation.md) now uses the same
preview and undo driver. `just live-edit` prints the [combined result](../scripts/explorer/raw/live/two-components.json).
The test counts above refer to the original Explorer run. See the
[updated review](framework-progress.md) and [native first-frame study](live-width-next.md).

The [capture follow-up](live-capture.md) replaces reconstruction of the
original draw with a fresh replay from the live owner. It also runs
the isolated candidate on that captured state before the first write.
