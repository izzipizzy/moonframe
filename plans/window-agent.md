# Inspect one running window

15 December 2026. A trusted host can give one agent a private connection
to its initial GPUI or Rune window. The user picks a control. The agent can
ask whether the component that drew it still matches. The Luau app needs
no agent API. Explorer and Inbox are examples, and the host supplies the
owner and allowed inputs for its own app.

The default connection is read-only. Hosts can separately approve a
[staged preview and reversible edit](window-edits.md) or authorize
[actions and redacted explanations](window-actions.md) on either renderer.
With an explicit [proposal grant](reviewed-edits.md), the client can
also suggest emphasis for a hint. The host reviews the patch privately.
Only grant action access for owners with shareable action names and IDs.

## Try the inbox

Run `just window-agent gpui` or `just window-agent rune` in a terminal.
The [example](../crates/moonframe-app/examples/window_agent.rs) loads ten
synthetic conversations without a user overlay. Leave stdin open. Type
one JSON object per line and read each answer on stdout.

1. Send `{"method":"describe"}`, then `{"method":"status"}`. Expect `waiting`.
2. Select the draft, click **Pick conversation**, then click the draft row.
   On GPUI the native inspection card is separate from the private reply.
3. Send `{"method":"status"}` again. A successful pick returns an opaque
   revision, `current: true` and the summary below. A pick outside the
   inbox or cancellation uses up the grant. Restart for another grant.
4. Send `{"method":"verify","revision":"TOKEN"}` with that revision.
   Change the selection and verify again. The checked tree should differ.
   Reselect the draft. The tree can match again on a newer draw.
5. Send `{"method":"release","revision":"TOKEN"}`. Status now reports
   `released`. Closing the input also ends the session.

```json
{"version":1,"kind":"module","state":true,"props":false,"reads":0,"inputs":0,"windows":0}
```

The report covers the whole picked owner. Here that is the inbox module,
including all its built rows. There is no row ID in the response. The
booleans indicate presence, the counts describe the captured draw, and
`windows` counts explicit list ranges. A picked module may include private
content in memory. The client never gets its tree, data, code or paths.
The existing developer inspector has its own local reporting behavior.

## Where authority lives

The [builder and worker](window-transport.md) bind a host-chosen
`CaptureGrant` to one pair of endpoints. The last call to
`capture_on_pick` or `window_agent` wins. The host must opt in before
launch and choose a trusted peer. A mod can start ordinary inspection.
A click by itself confers no permission. There is no public listener or
way to attach to an arbitrary process.

The [session](../crates/moonframe-providers/src/window_agent.rs) arms the
[one-use picker](live-capture.md) in the original window. An outstanding
request schedules one wake per step. Stream preview has two steps. Only a worker waits for stream I/O. A dropped
client revokes the picker before the next wake. The UI discards the saved
capture on cleanup. Window close disconnects pending requests. A host
using blocking streams also needs to interrupt a stalled reader or writer
when joining its worker.

Two results answer different questions.

- `current` asks whether the original draw is still valid. An identical
  redraw can make it false. Undo never restores the old authority.
- `matches` compares the checked tree, including hidden messages, and the
  set of input keys read by the same mounted instance. It does not compare
  pixels, focus, source bytes or arbitrary private state. A missing mount
  returns `missing`. A new mount with the same key returns `stale`, even
  if that replacement reads an unapproved input.

## What we observed

Both native tests selected a conversation in a scrolled list, inspected it,
changed the draft preview in a temporary Luau file, reloaded, restored the
original bytes and reloaded again. The client stayed read-only.

| Stage | matches | current |
| --- | --- | --- |
| Pick | true | true |
| Edit | false | false |
| Undo | true | false |

- [GPUI measurements](window-gpui.md) kept the avatar at (10, 133) and
  the same focused handle after scrolling 4,619 points. A pop-out sharing
  the workspace could previously consume the main grant. The host now
  distinguishes those windows for agent picks and cancellation.
- [Rune measurements](window-rune.md) kept the selected row at (0, 147)
  and scroll offset at 2,059. The inspection overlay initially stole the
  search field's focus. Preserving focus on press fixed it. Typing and
  deleting after each reload reached the original input.
- These are separate native workloads. Each checks continuity within its
  own window. Their different fixture sizes and origins preclude direct
  cross-host coordinate comparisons. Both use explicit reload. Neither
  measures file watcher timing or physical display latency. Both fixes
  use existing renderer APIs.

The [process check](../scripts/explorer/window_session.py) drives an
offscreen Rune child through private pipes, replays three taps and checks
the complete status, verification and release replies. Run from the repo
root with a Rune build, adjusting the binary path for a custom target dir.

```sh
cargo build --locked -p moonframe-app --no-default-features --features rune --example window_agent
uv --no-config run --no-project python -B scripts/explorer/window_session.py target/debug/examples/window_agent
```

The background GPUI example answered a piped status request with
`waiting` and rendered the inbox. Its full pick sequence used GPUI's
headless input harness inside the host process.

## UI work per request

Apple M4 Max, macOS 27.0.1, release build. The [test](../crates/moonframe-providers/src/window_agent/tests.rs)
opens the real demo with messaging enabled, selects the draft and reuses
the same draw. Each iteration installs a fresh connection, picks, requests
status, verifies, releases and checks that the view counter never changed.
Four warmups precede [64 samples in nanoseconds](../scripts/explorer/raw/live/window-session.csv).

| Operation | Median µs | p95 µs | Max µs |
| --- | ---: | ---: | ---: |
| Pick and freeze | 61.667 | 83.541 | 91.583 |
| Status | 1.125 | 1.250 | 3.250 |
| Verify | 4.438 | 4.792 | 5.792 |
| Release | 3.709 | 4.541 | 4.833 |

Pick times `finish_capture_pick` with a known owner. Other samples time
`WindowAgent::drain` with a request already queued. Results exclude native
hit testing, scheduling, pipe I/O, JSON parsing and presentation. p95 is
the 61st sorted value. These are initial costs for a small app. Larger
trees can cost more to copy, compare and drop.

```sh
cargo test --locked --release -p moonframe-providers --lib -- window_agent::tests::inbox_session_cost --nocapture --test-threads=1
```

## Follow-up

The [edit experiment](window-edits.md) now exercises a guarded VM swap
and undo through this connection. The file reload tests above remain a
separate control. The original read permission alone cannot stage code.
