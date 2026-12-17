# Reviewing a width threshold

A 239-point Explorer pane hides file sizes at 240. The trusted host
offers “Show file sizes from 220 points” under an opaque choice key.
The [provider tests](../crates/moonframe-providers/src/window_agent/tests/threshold.rs)
exercise both directions on the shipped module. A second module hides
a deadline by raising a minimum from 80 to 100 on a 90-point row.

## What the host authorizes

1. Supply the complete trusted Luau file, module, semantic target, public
   feature, constant, original integer and finite choices to
   [ThresholdGrant](../crates/moonframe-providers/src/window_agent/proposal/threshold.rs).
   The host reviews every use of the constant, including future mounts.
   The source line must be a unique plain `local NAME = integer` declaration.
2. Install `with_threshold_proposals` alongside action discovery and
   inspection. The peer can request one choice through `propose_site`.
   The current pick must match the grant and the public decision must
   identify the same feature, minimum and source line. Applying a choice
   must cross the current width. A band or an unknown width cannot prove
   that crossing.
3. Supply independent capture grants for the base module and the picked
   instance. Extra mounts and scoped projects are rejected. Keep the
   pending review in the window and run the job on a worker. The original
   and candidate run in fresh VMs on each draw's serialized inputs.
   The unpicked base view must stay identical. The picked view can add
   or remove a trailing passive text cell on rows sharing the decision,
   preserve a fixed slot or adjust one measurement cap. The module may
   publish the same numeric change in one tab default.
4. Inspect the private candidate. Explicit approval checks the original
   draws and freshly read disk bytes through the
   [review](../crates/moonframe-providers/src/window_agent/proposal/threshold/review.rs).
   Publication is a separate host call to `commit_reviewed` in a disposable
   project. It checks the destination and displaced source again.
   Report a write only on success. A verified load confirms the chosen
   intent. The renderer separately attests to a draw.

## Undo

Keep the inverse only after successful publication. Arm a fresh pick
with `ThresholdMode::Undo`. The same owner, target, path and exact applied
bytes must still match. Review the inverse against the new draws and
repeat the approval and publication steps. Only the source travels back.
New selection and open folders are inputs to the review. A later source
edit blocks undo, even when it changes only a comment.

A replay checks built rows on captured inputs. It cannot prove the
behavior of future event handlers or unseen rows. The host decides
whether to trust the module and whether to publish.
