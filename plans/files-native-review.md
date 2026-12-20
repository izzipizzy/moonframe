# Following an authored Files change through undo

On 15 December 2026 both independent [Luau submissions](files-attempts.md)
passed on both native hosts, including a second run in reverse host order.
Undo restored the original size labels and retained the later keyboard
cursor and scroll position. At the first draw a label can still be fading
out, or missing during a resize. Those are different states.

## What crossed the approval boundary

A host can now review a complete local program against one captured draw.
The [shared driver](../crates/moonframe/src/e2e/files_review.rs) exercises
this with two **fixed, reviewed test inputs**. It reconstructs the submissions
from the pinned Files starter. A GPUI test compares both starter and candidate
SHA-256 hashes to the [recorded submissions](../scripts/explorer/raw/authoring/files-attempts-v1.json).
Both hosts use that same code. The ordinary author shared the threshold with
the measurement cap. The declarative author changed the existing minimum.

1. The host picks a disposable project, the Files instance and the module
   it authorizes for replacement. The tests use a known component with
   synthetic file listings. The [independent checks](files-attempts.md#reconstruct-the-submissions)
   ran the candidate against keyboard navigation and semantic selection, including
   the sidebar and effects. The live test uses a larger scrolling list.
2. At 239 logical points the test selects main.rs and scrolls 12 points.
   The host captures the current `explorer#files` draw with permission to
   read `files` and verifies baseline replay. The starter predates
   [selection declarations](selection-reasons.md). Its two explanations
   require reading the code to distinguish the causes.
3. [ModuleReview](../crates/moonframe-providers/src/window_agent/proposal/module.rs)
   takes the exact before and after bytes from the trusted application.
   The [core check](../crates/moonframe-core/src/workspace/capture/edit.rs)
   verifies the live draw, its inputs, its backing module and its loaded
   source. The decision also checks the latest disk bytes. This changes
   the entire module, including other mounts of Explorer. A host must
   authorize that scope and assess the candidate independently.
4. The [worker](patch-commit.md) accepts only the approved module at
   the loaded source path in the disposable project. It checks the
   displaced bytes again. Tests exercise a second project with identical
   source, an obsolete draw, a different owner, changed disk contents
   and an intervening save after undo approval. A newer write survives.
5. A real filesystem watcher causes full reload. After resizing to 240,
   241 and 239, two Down presses move the cursor onto the same file.
   A new 16-point scroll replaces the earlier position. Undo captures
   this newer draw and reviews the reverse edit independently. The
   host restores the module bytes while retaining newer state.

The client has no new network method, filesystem permission or way to
submit Luau through the hint channel. The decision is scripted in a
headless test. There is no interactive human approval result. A host
that chooses a disk destination must still own the temporary project.
Only the test drivers block on the receipt. Keep I/O off live UI threads.

## What each host observed

- [GPUI](../crates/moonframe/src/e2e/explorer/review.rs) recorded the
  focused filter, selected path and root, cursor and inspector bounds. A
  passive test canvas captured each paint around reload. Reading only
  after draining the executor sometimes skipped a frame. The first paint
  now has to be exactly one inspector frame after the reload report.
  The file name's top went from 88 to 76 and later 72. It stayed at 72
  through undo. When present, the size was inside the pane, clip and
  viewport. A subsequent Down moved the cursor to 3.
- [Rune](../crates/moonframe-rune/src/tests/explorer/review.rs) recorded
  the focused field, semantic row, clipped rectangles, scroll, exit
  state and opacity. On the first apply frame the old size was exiting
  at opacity 0.9284493. At settle it was absent. On undo the size was
  active at 0.048440993 and reached 0.9997639 after 30 simulated frames.
  Escape cleared the cursor while keeping the saved file.
- On both hosts a 239 → 240 resize initially lacked an active size and
  241 → 239 initially retained one. GPUI already reported the requested
  width. Rune's rectangle was still moving. All settled readings matched
  the inclusive 240 rule. These observations describe native host state.
  A compositor sample is still needed to establish displayed pixels.

## Recorded runs

macOS, unoptimized test builds on a shared machine. Run A used GPUI then
Rune. Run B reversed the order. Each suite ran declarative then ordinary.
Numbers below are milliseconds from starting the review helper to the
first GPUI paint observation or the return of Rune's first frame.
Each cell gives A / B. The clocks include replay, approval, worker write,
watcher scheduling and reload. The helpers returned in 5.5–6.7 ms.

| Host and source form | Apply | Undo |
| --- | ---: | ---: |
| GPUI ordinary | 409.652 / 426.322 | 394.656 / 406.333 |
| GPUI declarative | 429.578 / 419.473 | 398.476 / 407.366 |
| Rune ordinary | 216.178 / 208.965 | 202.710 / 200.347 |
| Rune declarative | 210.118 / 200.969 | 201.861 / 202.769 |

An earlier [Rune verification run](../scripts/explorer/raw/authoring/files-rune-pilot-v1.log)
had much later watcher wakes on apply (131.115 and 138.304 ms).
Its first frame returned at 332.372 and 339.703 ms. In the paired runs
the apply wakes fell between 15 and 17 ms. The pilot had no matched GPUI
run and the cause of that delay is unknown. Preserve it separately.

Use these as correctness traces. The sample is small and the two
schedulers, animation models and endpoints differ. GPUI debounces
events. Rune advances a simulated clock. Two runs of the same candidate
are still a single author attempt.

- [GPUI frames](../scripts/explorer/raw/authoring/files-gpui-frames-v1.csv)
  preserve inspector frame numbers, pane width, cursor (zero means none),
  name y and the optional label rectangle. Read each settled row with
  its preceding transition. [GPUI microseconds](../scripts/explorer/raw/authoring/files-gpui-times-v1.csv)
  give return from review, watcher event, reload start and end, then
  first paint. `before` is the pre-reload frame number.
- [Rune frames](../scripts/explorer/raw/authoring/files-rune-frames-v1.csv)
  distinguish requested and observed width. Revisions are opaque within
  each instance. [Rune nanoseconds](../scripts/explorer/raw/authoring/files-rune-times-v1.csv)
  give return from review, wake, frame start, first return and settled
  return. Settled elapsed includes the first inspection. The last field
  times only the 30 calls to advance the runtime.

Run these from the repository root. Preserve the four test streams in
order. The CSV files prefix the diagnostic rows with the run and arm.
Use each `files_gpui_arm` marker until the next one. Rune emits its arm
on every row.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe-providers --lib -- source_files::commit::tests window_agent::tests::save::proposals
cargo test --locked -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging,studio -- explorer::review explorer::files_sizes_follow_the_allocated_pane --nocapture --test-threads=1
cargo test --locked -p moonframe-rune --lib -- explorer::review explorer::files_sizes_follow_the_allocated_pane --nocapture --test-threads=1
```
