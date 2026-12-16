# Preview spacing and text styles in a live Luau mod

The [core transaction](window-transaction.md) defaults to text strings.
A trusted host can opt into three more properties for a specific pair of
reviewed source strings. Keep the original and replacement modules private.

```rust
let mut preview = capture.preview_presentation(ws, grant, before, after)?;
let counts = (preview.changed_texts(), preview.changed_layout(), preview.changed_styles());
// After separate approval, while the captured draw is current
let mut undo = preview.apply(ws, grant)?;
```

For example, start with this view and keep the calls on the same lines.

```luau
return ui.column { gap = "small",
    ui.text { text = "Title", tone = "muted", weight = "normal" },
    ui.text "Details",
}
```

Change the gap to `"large"`, the tone to `"accent"` and the weight to
`"bold"`. The counts are `(0, 1, 1)`. Changing the title string too gives
`(1, 1, 1)`. The default `preview_edit` rejects both candidates.

| Count | What contributes one |
| --- | --- |
| `changed_texts()` | A text node with a different string |
| `changed_layout()` | A row or column with a different `gap` |
| `changed_styles()` | A text node with a different `tone`, `weight` or both |

The [checker](../crates/moonframe-core/src/workspace/capture/edit/presentation.rs)
starts at the root and descends through rows, columns and built list rows.
It copies only these fields into the baseline replay and requires full tree
equality afterwards. A change to a class, inline style, source line recorded
on a node, child slot, action, input value, focus flag or list row height
still fails. Both modes share the checks for reads, initialization effects,
state, props, rules and module declarations.

Counts measure differences in checked properties. Theme defaults can make
two values look alike. Spacing and font weight can change actual positions,
wrapping and hit areas. Review the result in the target renderer. Only the
current draw is checked, so review all source changes, including handlers
and rows outside the list window.

A preview requires a difference in the built tree. Strict undo still
requires the installed revision. After a later draw, explicit recovery
uses the original edit mode and can stage an identical tree if the edited
content is no longer shown.

[Focused tests](../crates/moonframe-core/src/workspace/capture/edit/presentation/tests.rs)
exercise both modes against a real Luau workspace.

```sh
cargo test --locked -p moonframe-core --lib workspace::capture::edit::presentation
```
