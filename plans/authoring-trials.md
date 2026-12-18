# Matched Files authoring trials

**The behavioral comparison works. Ease of authoring remains unmeasured.**
Both Luau programs passed the same checks on the mounted Files tab. Both
mechanical edits inserted two bytes. Neither result tells us whether a
fresh author can find the rule, explain the highlight or make the change
on the first try. This mechanical run included no independent attempts.

In a [separate follow-up with two fresh authors](files-attempts.md),
both first recorded submissions passed. The follow-up preserves their
actual edits and explanations separately from these controls.

## Give one project to a fresh author

Build the [runner](../crates/moonframe-docs/examples/files_authoring.rs)
in the coordinator's checkout. Each preparation requires a new directory.
The compiled runner works outside a checkout and reads no live project
source for its starting point.

```sh
cargo build --locked --release -p moonframe-docs --example files_authoring
runner="$PWD/target/release/examples/files_authoring"
work="$(mktemp -d)"
"$runner" prepare ordinary "$work/a"
"$runner" prepare declarative "$work/b"
"$runner" inspect "$work/a"
"$runner" check "$work/a"
```

The last command intentionally returns failure on an untouched project.
The same is true of the other arm. Use the following protocol for future
independent attempts.

1. Assign each fresh author one project only. Alternate assignment across
   pairs. Give both the identical [task](../scripts/explorer/authoring/task.md),
   the same editor, inspection and checking commands, context and time
   limits. Keep this report, the checkout, runner source, other project
   and controls unavailable. Expose only `inspect` and `check` through
   the coordinator. The project contains its own editable Luau and an
   arm label. This is an open comparison of two source forms.
2. Save the first submitted project, explanation and complete JSON result
   before returning feedback. Preserve each correction separately. Capture
   elapsed author time externally and obtain any token counts from the
   actual session with its model and tokenizer. Record unavailable fields
   as unknown. Keep these records separate from `controls`.
3. `inspect DIR` runs the submitted source in isolation and returns actual
   row explanations after selection and Down navigation plus size visibility.
   `check DIR` starts with the arm's original program, selects a file,
   moves the keyboard cursor and reloads the submitted component in place
   in that private workspace. A behavioral failure returns nonzero with a
   diagnostic and source byte counts. The checker refuses modified support
   files and does not run the directory's own shell or providers.
4. Have a reviewer assess the explanation, appropriateness of the edit
   and readability. The runner records the presence of `EXPLANATION.md`.
   A passing behavioral result does not grade that explanation. Have each
   renderer verify actual focus, scrolling and clipping separately.

## Coordinator notes and answers

The [starter](../scripts/explorer/authoring/starter.luau) is the Explorer
source at `ed2b3f440b322996361c68288cad52667211eb6e`, with the inline
minimum restored from 240 to zero as in the [earlier live edit](../crates/moonframe-docs/examples/live_edit/explorer.rs).
It is stored locally for offline and shallow checkouts. The shipped
measurement strip still caps its width at 240 in both arms. This existing
clue makes this a small maintenance task. Concurrent changes to the
installed Explorer cannot change the trial. Both programs use the same
stylesheet, icon component and strict Luau settings embedded at build time.

The ordinary arm compares the pane width with an inline number. The
declarative arm groups the minimum and existing formatter in a frozen
local Luau table. It uses a blank line so UI calls retain their original
line numbers. Its consumer compares with the table's minimum. This tests
one small data declaration within Luau. It introduces no framework API
or language. The positive controls change the minimum from 0 to 240.
Removing the common byte prefix and suffix leaves two inserted bytes
in each case. Starter sizes are 13,189 and 13,284 bytes respectively.
The checker accepts equivalent edits that move source lines.

The [behavioral driver](../crates/moonframe-docs/examples/files_authoring/behavior.rs)
uses a single synthetic seven-entry `files` input with a four-row virtual
window starting at index 2. It includes an ignored zero-byte file,
`main.rs` (12 KB), a Markdown file (1.5 MB) and a file with no size.
The unframed sidebar stays free of sizes. Each load produces the same
intercepted request for sizes. No real provider runs.

- The driver discovers and invokes `explorer.select` on `/sample/main.rs`.
  Without a cursor, the path and selected root determine the highlight.
  The filter field's actual Down messages move the cursor to the same
  row. The cursor takes precedence, so the next Down highlights the
  Markdown file even while the selected path remains `main.rs`.
  Up restores the highlight. These are assertions against the pinned
  source, rendered rows and retained state. In both paths the public
  explanation reported `tree-selected`, a read of `files` and line 230.
  It left the selection predicate, winning style, bounds and presentation
  unknown. A matching explanation alone cannot distinguish the causes.
- At reload the pane width is already 239. The check then sends
  241, 239, 240, 239.5, 160, 320 and 240 through the actual measure
  message. All sizes are initially available at every supplied width.
  After the edit, existing size labels appear exactly at widths of
  240 or more. The driver repeats the sequence after reselecting without
  a cursor. The runner checks 15 public trees per program, the selected
  path and root, cursor, highlight, filter field, requested scroll row,
  list window and anchor. It rejects additional host or provider effects.
- Both arms reject the unedited program and wrong thresholds of 239 and
  241. Tests also break selection migration, cursor migration, the Down
  binding, the provider request and sidebar behavior independently.
  The synthetic widths include values above the normal measurement cap.
  A core message has no native layout delay. The experiment cannot tell
  when a renderer corrected the first frame or what pixel stayed under
  the pointer.

## Mechanical measurements

[Raw observations and ordered samples](../scripts/explorer/raw/authoring/files-size-v1.json)
were collected on macOS on 15 December 2026, in one optimized process
on a shared machine. Two warm-up pairs preceded 32 recorded pairs.
Ordinary ran first in odd pairs. Each arm starts in a new temporary
workspace. Source generation, staging, inspection and assertions are
outside the timers. Reload measures `Workspace::reload` including its
reads. The width sequence sums seven `Workspace::send` calls with the
cursor active. Each caused one full view run. The second width sweep
checks correctness only.

| Microseconds | Ordinary median / p95 | Declarative median / p95 | Median paired change |
| --- | ---: | ---: | ---: |
| Reload | 1593.3 / 2117.0 | 1544.9 / 2021.7 | −55.9 |
| Seven width sends | 669.1 / 829.3 | 673.4 / 899.3 | +6.0 |

The [report](../scripts/explorer/authoring/report.py) uses the midpoint
median and nearest-rank p95. Each paired change subtracts ordinary from
declarative within a pair. This one workload and small sample cannot
establish a speed advantage. These are runtime costs. Authoring time,
allocations, input and edit tokens, correction effort and human review
remain unmeasured. No other component or language was tested.

```sh
cargo test --locked -p moonframe-docs --example files_authoring
"$runner" controls 32 > "$work/controls.json"
uv --no-config run --offline --no-project scripts/explorer/authoring/report.py "$work/controls.json"
```

Separate strict analysis with the repository's luau-lsp 1.70.1 reported
no diagnostics for the Explorer component in either starter or either
mechanically edited project. Repeat for each project before and after
the edit, with the repository definitions and its copied `.luaurc`.

```sh
target/tools/luau-lsp-1.70.1/luau-lsp analyze --flag:LuauSolverV2=true \
  --platform=standard --definitions=@moonframe=types/moonframe.d.luau \
  "$work/a/mods/explorer/main.luau"
```
