# Keep Luau and measure what the declaration buys

15 December 2026. **Keep Luau for all ten workloads.** Three workloads have
independent author pairs. The palette has both mechanical controls and two
first submissions. Seven workloads still lack a matched
maintenance comparison. None establishes a language limitation. The
[original study](semantic-runtime.md#the-explorer-experiment) asks how much
effort it takes to understand, change and verify an interactive program.
Counting lines in a prepared solution answers only a small part of that.

## Evidence and next discriminating test

| Workload | What we know | Decision in Luau and next paired test |
| --- | --- | --- |
| Explorer / Files | [Both first submissions passed](files-attempts.md) and [both hosts applied and undid them](files-native-review.md). The starter already measured width. | Keep the measurement separate from the display rule. Repeat at 239/240/241 with current selection declarations and check the first and settled draws. |
| Conversation list | [Both authors hid drafts](inbox-attempts.md) across two consumers. [Native review](inbox-native-review.md) passed. | Keep the shared component. Repeat with a changed peer during review and require fresh approval for undo. |
| Command palette | [Both authors passed](#independent-submissions) on four looks. The [earlier audit](agent-audit.md) tested discovery. | Keep typed action identity and private presentation separate. Try a new rule that the starter cannot already express. |
| Tab strip | [Tabs](../app/components/tabs.luau) already key tabs by ID. No pair. | Change close availability for pinned tabs. Reorder, retain selection and reject a queued close. |
| Settings form | [Settings row](../app/components/settings-row.luau) already takes a reason and arbitrary controls. No pair. | Show a managed setting's reason and verify its child cannot write by keyboard or pointer. |
| Data table | [Table](../app/components/table.luau) separates sort keys and row IDs. No pair. | Disable sorting one column, sort another and retain checked IDs through regrouping. |
| Search field | [Search](../app/components/search-field.luau) exposes change, submit and cancel. No pair. | Make Escape clear before dismiss. Check parent messages, focus, composition and late results. |
| Dialog | [Dialog](../app/components/dialog.luau) delegates dismissal. No pair. | Block dismissal during submission across Escape, backdrop and close, then restore focus on completion. |
| Tree view | [Tree](../app/components/tree.luau) distinguishes fold and selection. No separate pair. | Preserve selected identity across collapse and reorder with duplicate labels. Do not count Files twice. |
| Document editor | [DevTools Save](save-action.md) exercises a shared guard and shortcut. No matched authors. | Explain an in-flight save, edit before the reply, and verify dirty state, text and retry on failure. |

The last seven proposals are future acceptance criteria. Existing APIs show
where to test, without establishing usability. Keep a paper design as a list
of predictions only. Revisit syntax after the matched study if repeated
failures in both arms trace to a specific Luau constraint on provenance,
safe edits, static diagnostics or replay. First rule out missing host data
and an inadequate API. A shorter diff alone cannot justify a language.

## What changed in the palette

The [pinned source](../scripts/explorer/authoring/palette/base.luau) is the
supplied 16,597-byte base, SHA-256
`7caa4cc8f72d976399cac7c82dd59c03606da33051fd9f27a956471397db390b`.
It has no public commands. A [shared patch](../scripts/explorer/authoring/palette/actions.patch)
pins the typed row work from this milestone, including cursor tracking,
availability, Return and dispatch, with neutral prop documentation and
fallback for empty reasons. The [generator](../scripts/explorer/authoring/palette/trial.py#L44)
checks both hashes. No current app palette is read. Both arms start by
replacing detail with a nonempty reason on disabled rows. Both already
have the same typed actions. **The variable is the display rule.**

The [task](../scripts/explorer/authoring/palette/task.md) changes “Save first”
to “Local · Unavailable: Save first” when the command also has detail.
Ordinary Luau computes detail inline. Declarative Luau starts with a frozen
table specifying a prefix and whether to keep detail, plus an implementation
that understands both options. This anticipates the task. A smaller local
edit can result from moving work to whoever designed the starter.

| Mechanical control | Starter bytes | Edited bytes | Net bytes | Lines added / removed |
| --- | ---: | ---: | ---: | ---: |
| Ordinary | 19,100 | 19,246 | +146 | 6 / 1 |
| Declarative | 19,347 | 19,359 | +12 | 1 / 1 |

The declaration costs 247 extra bytes up front and 113 after the edit.
Both diffs touch one hunk. Bytes are UTF-8 source sizes. Neither edit was
authored independently. Both unchanged submissions failed the expected
row comparison. Removing the display guard in either solution also failed
because an enabled row showed “Ignore me”. Strict luau-lsp 1.70.1 reported
zero diagnostics for the two starters, two edits and typed parent. An early
fixture needed a state annotation. An early driver sent raw key names and
failed to move the cursor. It now uses the field bindings and Input::message.

## Acceptance and measured behavior

The [checker](../crates/moonframe-docs/examples/palette_authoring.rs#L234)
opens a real temporary Workspace per look with the [counting parent](../scripts/explorer/authoring/palette/parent.luau),
kbd and key-hints. No live app, renderer or provider runs. Each case checks
spotlight, classic, compact and cards in that order.

1. Filter to “run”, press Down to B, reload the edited component. Assert
   query, cursor index, focus request, row text, selection, target ownership
   and click availability. Exercise private and public reasons, missing and
   empty reasons, empty detail and an enabled command with a dormant reason.
2. Reject an old revision and disabled invocation. Return on B leaves zero
   receipts. Up and Return deliver A once, semantic invocation adds one A,
   and a private click adds one E. No host or provider requests escape.
   Only A and B appear in the child catalog. The parent catalog stays empty.
3. Search for a private reason fragment and find no rows or actions.
   Reorder A/B, change the reason to “Needs sync”, type “ru”, move to A
   and undo. The new query, highlight and three receipts survive. B reverts
   to the bare **new** reason. Undo here is a second file rewrite and reload
   in the scratch workspace. It exercises no approval or watcher.
4. For B after apply, all eight arm/look combinations report disabled,
   declared unavailable, effect send and declaration line 166. Row lines
   are 414 and 416 respectively. The redacted report omits “Save first”.
   Availability inputs, actual effect outcome, winning style, allocation
   and presentation remain unknown to the explanation. Parent state is an
   independent observation. The declaration line does not locate the text
   expression. The [raw record](../scripts/explorer/raw/live/seven-7-controls.json)
   retains one full observation per look and arm. Every timed repeat had
   to reproduce that arm's observations excluding durations.

### Reload samples

macOS 27.0.1 arm64, development build with debug info and incremental
compilation off, shared machine during concurrent work. One excluded
warmup per arm, then 16 pairs alternating which arm ran first. Each arm
ran in a fresh process per pair. Each timing brackets only synchronous
[Workspace::reload](../crates/moonframe-docs/examples/palette_authoring.rs#L225)
after writing the file. It includes loading the whole tiny project and
settling it. The table pools four looks per pair, 64 observations per cell,
with nearest-rank p95. Samples within a process can be correlated.

| Stage | Ordinary median / p95 ms | Declarative median / p95 ms | Median paired difference, declarative minus ordinary |
| --- | ---: | ---: | ---: |
| Apply | 9.736 / 22.505 | 9.595 / 16.640 | +0.042 ms |
| Undo | 9.775 / 16.347 | 9.968 / 17.508 | +0.259 ms |

The median of matched differences can have a different sign from the
difference of medians. These noisy debug measurements support no speed
ranking. There are no allocation counts, token counts, author times,
correction costs, first-pass rates, dependency precision measurements or
human readability scores for the mechanical controls. No native focus, clipping,
accessibility, presentation latency, idle activity, inspection overhead,
second-window stall, locale/theme/width matrix or unfamiliar-app discovery
was measured here. A French string tests text handling only.

## Independent submissions

Two fresh agents each received one prepared directory and the same task.
The [session record](../scripts/explorer/raw/authoring/palette-sessions-v1.json)
gives the time budget and observed finish bounds. Access was limited by
instruction. Each session indicated completion within 42 seconds of launch.
The coordinator froze both directories before running checks. There was
one submission per arm and no feedback. Token costs and human review remain
unknown. The two raw records include exact diffs, explanations, strict
diagnostics and the four individual reload and undo times.

| First submission | Net bytes | Strict diagnostics | Looks passed |
| --- | ---: | ---: | ---: |
| [Ordinary](../scripts/explorer/raw/authoring/palette-ordinary-attempt-v1.json) | +159 | 0 | 4/4 |
| [Declarative](../scripts/explorer/raw/authoring/palette-declarative-attempt-v1.json) | +12 | 0 | 4/4 |

Both explanations correctly located the parent's guard, distinguished
private text from public metadata, described the parent receipt and
specified how to undo the edit. The ordinary author composed detail in
the row loop. The declarative author changed two existing values. The
declarative starter already paid 247 bytes for this flexibility. The
ordinary submission ended up 100 bytes smaller overall. This pair shows
the benefit of a prepared rule for a predictable change. It gives no
evidence of a faster author, renderer or language. Neither candidate was
installed in the app. Both paths still need independent live review.

## Reproduce and assign

Use the repository root, Python 3.10+, system patch and the already installed
pinned luau-lsp. Without the analyzer omit `--lsp "$lsp"` and record static
diagnostics as unavailable. Rebuild after changing embedded support files.
The raw record includes input, executable, checker and definition hashes.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
trial=scripts/explorer/authoring/palette/trial.py
lsp=target/tools/luau-lsp-1.70.1/luau-lsp
work=$(mktemp -d)
cargo build --locked -p moonframe-docs --example palette_authoring
python3 "$trial" controls --lsp "$lsp" > "$work/controls.json"
python3 "$trial" prepare ordinary "$work/a"
python3 "$trial" prepare declarative "$work/b"
```

Give each fresh author only one directory. Keep the report, generator,
other project, answers and checker unavailable. Use identical model,
reasoning effort, tools, context budget and four-minute limit. Alternate
assignment across pairs. Start an external clock at launch. Paste this
prompt, substituting only the absolute path.

> Immediately cd to DIR, your only project. Read TASK.md and work solely
> from this directory. No other projects, history, agents, memory, git,
> network, tests, execution of project code or visible windows. Four minutes,
> one submission. Reply DONE when finished.

Stop at DONE or timeout. Archive each directory and timestamps before
feedback. Record timeout, incomplete work and isolation by instruction
where applicable. Check the frozen copies from the coordinator's checkout.
Save stdout even on nonzero exit. For the directories above, run

```sh
python3 "$trial" check ordinary "$work/a" --lsp "$lsp" > "$work/a.json"
python3 "$trial" check declarative "$work/b" --lsp "$lsp" > "$work/b.json"
```

Keep submissions separate from controls. The checker records a diff and
explanation, rejects support edits and requires a nonempty explanation.
A reviewer must assess its accuracy, readability, scope and generality.
Log first outcome, diagnostics, elapsed time and actual session token counts
or unknown. This one-submission design cannot measure self-correction.
If studying corrections, preregister a separate equal feedback budget and
retain every snapshot. This prepared maintenance trial cannot establish
the [picked-window milestone](framework-progress.md#next-milestone).
