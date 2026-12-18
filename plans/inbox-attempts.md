# Two authors hide the same draft

On 15 December 2026 two fresh ACP sessions received the same synthetic
[task and example inputs](../scripts/explorer/raw/authoring/inbox-attempts-v1.json).
Each worked in a separate directory on a copy of the same conversation
list. The ordinary starter is [pinned here](../scripts/explorer/authoring/inbox-starter.luau).
The other copy added a frozen Luau table and an expression that honored it.
Both initially showed private draft text. Neither author was given an edit,
a source location, an answer from another author or a running app.

| Submission | Edited line | Launch to DONE |
| --- | --- | ---: |
| Ordinary | Assign the label in the draft branch | 29.552 s |
| Declarative | Change the label and set `showText` to false | 19.106 s |

Each made one submission. Both explanations identified that the change
would reach both panes and described how to restore the original display.
They correctly left refresh and interaction behavior for host verification.
Both changes are local to the display string. The task concerned hiding
previews, which leaves the input accessible to the owner and to any
developer explicitly authorized to capture that owner.

This trial measures whether the author could express the change in one
attempt. It gives no evidence of a speed advantage. Each arm has one
observation, the authors started concurrently and the clock includes agent
startup and writing an explanation. Isolation was by instruction. The
declaration and its implementation cost extra code prepared ahead of time.
Unlike [Files](files-attempts.md), there was no inspection command and no
feedback loop. Context tokens, edit tokens, allocations, human review
and discovery from an arbitrary application were unmeasured.

## Reproduce the edit

The recording includes the task, original SHA-256, unified diffs for both
starters and submissions, raw elapsed nanoseconds and both explanations.
Apply the starter diff to the pinned file when nonempty, then apply the
submission diff. Verify each result against its recorded SHA-256.
The [native driver](../crates/moonframe/src/e2e/inbox_review.rs) constructs
the same programs and runs an isolated preview before each direction of
the edit. See [native observations](inbox-native-review.md) for what the
renderers drew. A candidate that draws the expected tree may still be
partway through a visual transition.

## Review every current consumer

The Files trial edited a mod. Here the edited program is a component
loaded by two different mods. The trusted host separately authorizes
the entire component, including its future uses. It supplies one capture
and input grant per current consumer. The
[core check](../crates/moonframe-core/src/workspace/capture/edit/library.rs)
looks up just that name in each VM's import cache. It includes transitive
and dynamic imports and retains earlier uses until that VM goes away.
It rejects missing, duplicated, unrelated or stale draws. Scoped projects
and consumers without a checkable mod draw are unsupported.

[ComponentReview](../crates/moonframe-providers/src/window_agent/proposal/module.rs)
checks the current loaded source and the freshly read disk baseline. The host
authorizes `component:conversation-list` separately from any same-named
mod. The [worker](patch-commit.md) binds that approval to the loaded
`components/conversation-list.luau` in a disposable project and checks
the displaced bytes again. Undo is a separate review of the reverse edit
with the current inputs. There is no new client write method.

Membership and freshness are checked at approval. No lock holds the view
still until reload. A new user of the component after approval can see the
new source. The [regression test](../crates/moonframe-providers/src/source_files/commit/tests.rs)
covers a second consumer with a newer draft, a third consumer importing
the component before approval, and a competing write after approval.
