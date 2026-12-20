# Replaying a captured owner

Call `capture.replay()?` on an authorized, in-process
[`ComponentCapture`](../crates/moonframe-core/src/workspace/capture.rs).
The result contains a newly checked `view` for the trusted host and a
`matches` verdict. The view can contain private labels, paths and action
payloads. Expose only the verdict to a client that lacks access to the tree.

## What runs

Each [replay](../crates/moonframe-core/src/workspace/capture/replay.rs)
opens a fresh sandbox under the original owner name. Loaded mods share
immutable source text with the bytecode cache. Eviction cannot change
the text held by a capture. A stateful component loads by name from the
captured scoped library, which also serves transitive `use` calls. Replay
works after the files and workspace are gone.

The top level runs again. Replay skips `init` and `update`, installs the
captured plain state and props directly, checks the owner's rules, and
calls the ordinary checked view reader with the captured app slices,
stylesheet, strictness and list windows. No previous rows are reused.
No workspace routes sends or starts providers. Luau logging and module
peak reports are disabled. The normal VM limits apply, including 64 MiB
for a mod, 8 MiB for a stateful component and 10 million interrupt checks
per call. Replay is synchronous and can consume those budgets.

## Reading the result

- `matches == true` means the entire checked `Node` and observed app read
  set both equal those of the captured draw. Hidden message fields count.
- A successful draw with either difference returns `matches == false`
  alongside the new view. For example, scrolling can accumulate reads of
  keys from rows that a fresh draw of the current window never visits.
- A failed load, rule check, draw or broken child returns
  `CaptureError::Replay` without the raw diagnostic. Ordinary non-breaking
  notes do not enter the comparison.

This checks one draw. It cannot establish source identity on disk, future
behavior, resolved styles, native layout, pixels or keyboard focus. Mounts
and instances remain references to other owners. Luau table identity,
metatables, captured locals, randomness and earlier calls are outside the
plain-data snapshot. Code that depends on them or mutates state during a
draw can diverge. A mismatch is a reason to stop before applying an edit.

[Focused tests](../crates/moonframe-core/src/workspace/capture/replay/tests.rs)
exercise deleted files, changed inputs and source, hidden message changes,
a stateful scrolled list, a changed read set with an identical tree, and sandbox limits.
