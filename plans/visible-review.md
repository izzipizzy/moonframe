# Live Studio shows the checked candidate

The [playground](../examples/live-studio/components/playground.luau) now shows
the label that the proposed Luau component produced during isolated replay.
This supersedes the separate property rendering described in the
[original walkthrough](live-studio.md). Property edits stay local until
**Preview**. **Proposed** and **Undo** appear only after a successful check.

## From replay to the window

1. The [reviewer](../crates/moonframe/examples/live_studio/review.rs) prepares
   a local review of the current shell. On the provider worker, the original
   and candidate programs both run against the captured inputs. The check
   still compares every selectable row, its selection and its click message
   in order, and requires the picked target.
2. The trusted host can call
   [inert_subtree](../crates/moonframe-providers/src/window_agent/proposal/module.rs)
   before `run_inert`. For each draw, the
   [worker](../crates/moonframe-core/src/workspace/capture/edit/library/job.rs)
   requires a unique keyed stack reachable through stack children at the same
   indices in both trees. The host sees the full pair for validation.
   Only the selected candidate subtree enters the passive projection.
   This keeps unrelated editors outside the preview. Unsupported content
   inside the subtree fails the entire job. The default still projects
   the whole draw. The limits remain 16 draws and 2,048 projected nodes
   combined.
3. After the live freshness check, Studio reads the passive `studio-label`
   wrapper. It accepts one stack with one or two text children, each at
   most 256 UTF-8 bytes. The local provider transfers stack direction,
   alignment, growth, gap and ordered text with its presentation fields.
   Luau draws that data inside the same sample frame and row furniture
   as the original. No spec branch computes placement there.
4. Changing the sample width or theme consumes the ticket and checks the
   same candidate again. The live pane stays put. While a request is
   pending, further sample controls are ignored. Approval replays against
   current work, compares the fresh label with the one held by the host,
   then rechecks the capture and original bytes before the existing
   reviewed write. A stale result needs a new preview. Reject drops the
   pending change. Undo uses the same checks and the current drafts.

The transfer is private to the trusted synthetic example. Text can contain
sensitive data. The model adapter receives only its existing request,
width and layout properties. No agent protocol method exposes the sample,
a tree, a ticket or approval. The subset covers Studio's generated labels.
It is not a general serializer for arbitrary views or styles.

## Focused evidence

The [shared tests](../crates/moonframe/examples/live_studio/tests.rs) ran
through both example crates with real Luau, provider dispatch, worker
replay, reviewed writes and explicit workspace reloads.

| Run | Result |
| --- | --- |
| [Rune example](../scripts/explorer/raw/visible-review/rune-final.log) | 18 passed |
| [GPUI example](../scripts/explorer/raw/visible-review/gpui-final.log) | 18 passed |
| [Provider review tests](../scripts/explorer/raw/visible-review/providers.log) | 9 passed |
| [Luau types](../scripts/explorer/raw/visible-review/types.log) and [Rune Clippy](../scripts/explorer/raw/visible-review/clippy.log) | Passed |

Each build compared 120 proposed samples with the actual reloaded component
across Explorer and Inbox, six layouts, five widths and two themes. The
comparison removes source lines and sample keys. A separate test changes
only the detail passed into the sample component to **13 KB** while the
live record stays **12 KB**. The old approval fails, a fresh sample shows
**13 KB**, and the reloaded live row still shows **12 KB**.

Missing and duplicate keys, a multiline editor in the sample, and oversized
text produced no ticket or sample. The suites also cover rejection, stale
targets, competing writes, refreshed undo, preserved folders and drafts.
The [initial type check](../scripts/explorer/raw/visible-review/pilot-types.log)
caught a union of callable types and optional transcript text. The final
code types the stack constructor explicitly and records only present text.
Other pilots and silent formatter logs remain in the
[raw directory](../scripts/explorer/raw/visible-review/).

These are automated tree and lifecycle checks. The timings include worker
scheduling and exclude frame presentation. They establish neither pixel
equivalence nor independent human review.

## Reproduce

Run from the checkout with the optional model adapter unset.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
check_review() {
  /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- timeout 270 "${@:2}"
}
check_review rune-final cargo test --locked --offline -j2 -p moonframe-rune --example live_studio -- --nocapture
check_review gpui-final cargo test --locked --offline -j2 -p moonframe --no-default-features --features markdown,alacritty,docs,messaging,studio --example live_studio -- --nocapture
check_review providers cargo test --locked --offline -j2 -p moonframe-providers --lib window_agent::proposal::module::tests -- --nocapture
check_review types just types examples/live-studio
check_review clippy cargo clippy --locked --offline -j2 -p moonframe-rune --example live_studio -- -D warnings
```

For the visible comparison use the [Rune replay](live-studio.md#reproduce)
at 6.5 seconds for Explorer or 3 seconds for Inbox. Allow the real worker
to settle between sample changes and approval.
