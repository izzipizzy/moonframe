# Preview and undo an approved Luau change

15 December 2026. A developer can now use the [private window
session](window-agent.md) to try one approved edit in a running app.
The host chooses the original module, its replacement and the permission.
The client chooses when to preview, apply and undo. Nothing in this
transaction writes a source file.

## Try it

Start the synthetic inbox from the repository root. Substitute `gpui`
for `rune` to use GPUI.

```sh
MOONFRAME_INBOX_EDIT=reversible just window-agent rune
```

The [launcher](../crates/moonframe-app/examples/window_agent.rs) embeds
the reviewed source at build time and changes the draft preview from
“Can we move our call to 2?” to “Unsent message”. Omit the environment
variable for read-only access. Set it to `preview` to try the candidate
without granting apply. Unknown values stop the launch.

Select the draft, click **Pick conversation**, then click that row.
Keep stdin open. Send these requests one line at a time, substituting
the revision from the indicated reply. Avoid changing the selection or
scrolling while trying the edit.

```json
{"method":"describe"}
{"method":"status"}
{"method":"preview","revision":"CAPTURE"}
{"method":"apply","revision":"PREVIEW"}
{"method":"verify","revision":"CAPTURE"}
{"method":"undo","revision":"APPLIED"}
{"method":"verify","revision":"CAPTURE"}
{"method":"release","revision":"CAPTURE"}
```

| Reply | What to keep |
| --- | --- |
| Status after pick | CAPTURE for preview, verification and release |
| Preview | PREVIEW for one apply. Expect `changed_texts: 1`. |
| Apply | APPLIED for undo while that revision is current |
| Undo | A new revision. The old tickets stay spent. |

Verification refers to the original draw. `matches` and `current` are both
true after preview and both false after apply. On undo only `matches`
returns to true. Approval covers a single attempt to stage the candidate,
including a rejected candidate. Restart the demo to try another.

## What an embedder authorizes

```rust
let (agent, client) = WindowAgent::new(CaptureGrant {
    owner: "inbox",
    inputs: &[],
});
let agent = agent.with_edit(before, after, EditPermission::ApplyAndUndo);
let app = app.window_agent(agent);
```

Both renderers re-export `WindowAgent` and `EditPermission`. Use the
[stream worker](window-transport.md) for `client`. Omit `with_edit` by
default. Configure it before installation. `EditPermission::Preview`
grants isolated evaluation only. `ApplyAndUndo` adds both operations
together so a client that can change a draw can always request its undo.
A successful preview remains mandatory. The session accepts method names
and revision tokens. It never accepts Luau, paths or permission changes.

**Trust both complete source strings.** The [core transaction](window-transaction.md)
requires the original loaded bytes and replays the captured draw. It checks
the replacement in another VM. A trusted embedding host using the core API
can inspect `preview.view()` until apply. The wire response shares only
change counts and a ticket. In text mode, only changed text nodes count.
Text can change at a root,
in a stack or in built list rows. Other checked fields, input reads, state
and props must agree. Source line changes at UI calls can invalidate
equality. This verifies one draw. Future event handlers and unseen rows
still require human review of the source.

Apply swaps the staged VM and checked view into the live slot. Undo restores
the actual original VM, including its local variables and row closures.
[Session cleanup](../crates/moonframe-providers/src/window_agent/edit.rs)
attempts the same guarded undo on release, client disconnect and window
close. A release while applied reports `undone` alongside `released`.
**If the owner has since drawn again, undo refuses to overwrite it.**
The candidate can remain active in memory after the connection ends.
Reload from disk to return to the saved source. Unloaded filesystem
changes are never observed or overwritten by this protocol.

## What failed during development

- Rune updated the draft immediately, but the text width animated. The
  [Rune test](rune-edits.md) checks the text on the first frame and the
  measured width after settling. The selection, keyboard focus and scroll
  position remained stable.
- A GPUI pop-out initially requested a different row range. Staging
  correctly returned `stale`. With aligned ranges the [GPUI test](gpui-edits.md)
  verified restoration in the shared workspace when the main window closed.
  The surviving Rune window also redrew the restored draft.
- A newer selection between preview and apply, or between apply and undo,
  blocked the operation and survived disconnect. No refresh is requested
  on a read, failed edit or successful preview.

The [process test](../scripts/explorer/window_session.py) starts a real Rune
child, picks by coordinates and checks exact replies on private pipes.
It uses virtual time. The GPUI checks use its native headless input harness.

```sh
cargo build --locked -p moonframe-app --no-default-features --features rune --example window_agent
for mode in read preview reversible presentation
do
    uv --no-config run --no-project python -B scripts/explorer/window_session.py target/debug/examples/window_agent --mode "$mode"
done
```

## Try the presentation and recovery grants

```sh
MOONFRAME_INBOX_EDIT=presentation just window-agent rune
```

Use the same pick, status, preview and apply sequence. The host uses
`with_presentation_edit(before, after, EditPermission::ApplyUndoAndRecover)`.
The [presentation grant](window-presentation.md) permits row and column
gaps plus text tone and weight. The [recovery permission](window-recovery.md)
is independent. Text-only edits can also opt in to recovery. Older
permissions gain neither capability.

In the example, `describe` reports `presentation: true` and permission
`apply_undo_and_recover`. The hint becomes bold and accented, and the gap
below it grows. Expect one layout change, one style change and zero text
changes. Now select another conversation and send the following requests.

```json
{"method":"undo","revision":"APPLIED"}
{"method":"preview_recovery","revision":"APPLIED"}
{"method":"recover","revision":"RECOVERY_PREVIEW"}
{"method":"verify","revision":"CAPTURE"}
{"method":"release","revision":"CAPTURE"}
```

Strict undo returns `stale`. The recovery preview checks the original
source against the current state and returns a new ticket. Recovery
restores the appearance and keeps the new selection. Both verification
flags are false because the original capture had a different selection.
If input races recovery, repeat the preview using APPLIED. The previous
recovery ticket is spent. Release and disconnect never trigger recovery.
Reloading even identical source invalidates the recovery path.

The native tests use different scrolled fixtures. Preview left geometry
unchanged in each. In [GPUI](../crates/moonframe/src/e2e/window_agent.rs)
the draft avatar moved from y=159.5 to 171.5 and back. The focused owner
handled Down after apply and again after recovery, advancing its counter
from 0 to 1 to 2. In [Rune](../crates/moonframe-rune/src/tests/inbox/window_agent.rs)
the draft row moved from y=178 to 202 and back at scroll offset 2059.
The search field kept `ab` through recovery and accepted `c` afterwards.
After 30 simulated frames the gap animation still left the row at
178.01563. The test now waits 60 frames and requires exact restoration.

## First measurements

These samples predate the presentation demo, which moved the hint into
the captured owner.

Apple M4 Max on macOS 27.0.1, release build, ten synthetic conversations,
one draft text changed. Four warmups then [32 measured cycles in
nanoseconds](../scripts/explorer/raw/live/window-edits.csv). Other builds
were running on the machine. Each cycle starts from a fresh grant and
capture. Each result, revision and verification verdict is checked outside
the timer. The 95th percentile is the 31st sorted sample.

| UI work | Median µs | p95 µs | Max µs |
| --- | ---: | ---: | ---: |
| Preview | 961.042 | 1,384.375 | 1,881.375 |
| Apply | 1.875 | 3.625 | 3.792 |
| Undo | 28.938 | 44.166 | 44.833 |

The [test](../crates/moonframe-providers/src/window_agent/tests/edits.rs)
times `drain_live` with the request already queued. Preview pays for
replay, initialization, validation and the candidate draw. Apply reuses
that work. Undo includes dropping the candidate VM. These numbers exclude
the initial pick, transport, native layout and presentation. These measurements cover
synchronous preview. The [stream worker](window-transport.md#preview-across-two-wakes)
now handles baseline replay for the initial preview. The ten-row result cannot
guarantee an 8.33 ms frame on larger apps.

```sh
cargo test --locked --release -p moonframe-providers --lib -- window_agent::tests::edits::inbox_transaction_cost --nocapture --test-threads=1
```

The [large input study](window-large.md) and [paired Luau experiment](window-indexed.md)
extend this measurement to 10,000 records and two viewport sizes.
