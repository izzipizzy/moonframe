# Live Studio

Pick a row, ask why its detail disappeared, change the Luau that draws
it, keep working and undo only the program change. This is a hands-on
version of the [opening story](../../docs/philosophy.md).

## Run from the checkout

On macOS or Linux, open the Rune example with

```sh
cargo run --locked -p moonframe-rune --example live_studio -- --no-user
```

For the GPUI example, run

```sh
cargo run --locked -p moonframe --no-default-features \
  --features markdown,alacritty,docs,messaging,studio \
  --example live_studio -- --no-user
```

Both use the same shell, provider and generated row components. The
example needs this checkout's Luau files. The launcher stages a disposable
project and registers the native provider. Each launch starts clean.
Use the commands above instead of linking this directory as a profile.
The files and conversations are sample data. Nothing sends mail or edits
your files. Approved changes and drafts last for this session.

## Inspect another thread while writing

1. Open **Inbox** and click **Map legend**. Type a draft in the reply
   field at the bottom of the left pane.
2. Choose **Inspect row**, then click the **Friday release** subject.
   The header shows **Inspecting Friday release** and **Open Map legend**.
   The first thread stays highlighted and its draft remains editable.
   Esc cancels the picker. An ordinary row click opens the thread.
3. Choose **Why?** to explain the missing time. At 239 points the
   inspector shows the hidden **09:35** value. Choose **Stack when narrow**
   and compare the checked label with the original. Try **Reject**, then
   ask again and **Approve change**. This changes the layout for all
   threads, including the open thread.
4. Continue typing in the original draft. Choose **Review undo**, then
   **Approve undo**. Times disappear again while the latest draft stays.

Inspection needs a visible row with a public width rule. If the layout
has no such rule, open the row normally to edit its properties. The
magnifying glass focuses the list filter.

## Try Explorer and the property editor

1. Pick **main.rs** in Explorer. Choose **Why?**. The size exists, but the
   pane is 239 points wide. Switch the lower left width to 240 to reveal
   **12 KB**. Go back to 239.
2. Type **Always show file sizes. Move them below the filename when the
   sidebar is narrow.** Choose **Send**. **Stack when narrow** sends
   the same request.
3. Compare Original and Proposed. Change the sample width and try Light
   and Dark. Each change runs the proposed Luau again in isolation.
   Approval returns when the checked sample is ready. The live pane
   stays put. **Full diff** shows the generated
   Luau. **Reject** drops the proposal. **Approve change** writes the
   reviewed component for all file rows in the disposable project.
4. Open **docs** and **tests**, then select **notes.txt**. Choose
   **Review undo** and **Approve undo**. Sizes disappear at 239. Both
   folders stay open and the new selection stays put.
5. In Properties, try **Below**, **Bold** and **Accent**. Choose
   **Preview**. Changing the live width invalidates the review. If a
   filter or closed folder hides the target, pick a visible row again.

The local planner accepts a small vocabulary. Try “hide below 220 pt”,
“before the title” or “bold accent, gap 6”. It needs no model or API key.
To send requests to an optional trusted executable, see the
[adapter contract](../../crates/moonframe/examples/live_studio/edit/model.md).
The model may propose five properties. The example owns the source, scope
and approval. Use only synthetic requests with an external adapter.

See the [inspection journey](../../plans/unified-review.md) for target and
reader checks, the [checked review](../../plans/visible-review.md) for the preview
tests and limits, and the [original walkthrough](../../plans/live-studio.md)
for offscreen replay.
