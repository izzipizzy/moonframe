# Why Rune submitted two more frames with motion off

17 December 2026 · [Windows](../scripts/explorer/rune-wakes/trials.csv) ·
[Submissions](../scripts/explorer/rune-wakes/submissions.csv) ·
[Reproduction and attempts](../scripts/explorer/raw/rune-wakes/notes.txt)

**Both residual submissions followed application wakes.** Rune had
already marked the input frame idle. A display tick delivered each
requested redraw. Neither residual frame indicated a running spring,
a due timer, stale state or pending input at the end of the step.
Rune's own image comparison considered both identical to their
predecessors.

## The last click, one submission at a time

The [motion fix](reader-motion.md) had left two commits after the
last color witness in each of four disabled-motion windows. We repeated
the same Luau workload with a [scratch Rune probe](../scripts/explorer/raw/rune-wakes/rune.patch).
All four repeats and all four matched controls showed this sequence.

1. **Press.** The successful press handler produces an input view commit
   (reason 2), a changed image and an idle decision. Moonframe's
   `Ui::workspace_mut` in `moonframe-rune/src/windows.rs` marks the
   workspace touched. The first touch outside a poll wakes the handles.
   Input handlers run after polling, so the next poll must still service
   provider messages, app requests and window changes.
2. **First residual.** Two App wake records and one redraw from a visible
   window drain precede the next successful draw. The display tick steps
   the runtime. The poll consumes the touch, returns changed and causes
   a view commit (reason 1). The image compares equal. The shared
   generation advances and `changed_workspace` wakes every handle,
   including the main window that is already polling.
3. **Second residual.** Again there are two App wakes and one visible
   redraw. The next tick submits the same image with **no view commit**.
   No further submission follows. Skipping only the main notification
   in step 2 removed this draw in every disabled-motion pair.

The wake probe counts events between successful submissions, including
redraw attempts that had to wait for a tick. It does not label individual
handles. The source path and the controlled intervention distinguish the
second broadcast from continuing animation.

## Controlled comparison

The [Moonframe experiment](../scripts/explorer/raw/rune-wakes/moonframe.patch)
used one binary with the policy off and on, alternating which ran first
within each launch pair. It preserves the handler wake, poll, changed
return, generation update and sibling notifications. It skips the main
handle only during a main poll with a prior touch, no new touch, no
other detected change and no pending outgoing work at either check.
It uses the existing main-first handle order. Each candidate window
skipped 27 notifications and retained two in-poll notifications.

Each row combines four fresh launches of 27 clicks. Between counts cover
24 intervals per launch from the previous color witness to the next
warm post. Final counts start at the last witness and end with the stop
request at least 1.26 seconds later. Equal counts are among final draws.

| Build | Speed | Between | Final | Equal | Whole session commits |
| --- | ---: | ---: | ---: | ---: | ---: |
| Trace only | 0 | 189 | 8 | 8 | 357 |
| Policy off | 0 | 188 | 8 | 8 | 350 |
| Policy on | 0 | 92 | 4 | 4 | 248 |
| Trace only | 1 | 691 | 80 | 0 | 988 |
| Policy off | 1 | 684 | 83 | 0 | 1,028 |
| Policy on | 1 | 688 | 80 | 0 | 1,047 |

With speed zero, the last submission arrived within 25.58 ms of the
witness in paired controls and 14.39 ms with the policy. With speed one
the tail contained changing images and active animation tracks until
the settling frame. Whole-session commits increased slightly in that
control. No window submitted after 500 ms. These observations do not
establish an enabled-motion benefit or an energy saving.

**Keep the first poll.** Before adopting the narrower skip, verify
visible sibling updates, pending and newly generated requests, menus,
provider work and live tooling under native input. This fixture exercises
a main window with a registered mod window. It cannot certify active
siblings or all sources of work. A concurrent checkout change restricted
the policy to instant motion. Both speeds here used the earlier isolated
scratch implementation. The newer checkout binary was not measured.

## Evidence and scope

- All 648 official clicks passed the native observer's alternating color
  and checked reader assertions. Three additional pilot windows passed
  separately. All 4,018 official drawable commits fell inside the matching
  Rune submit-to-return brackets on the guest Mach clock. Replay uses
  actual commit timestamps. It makes no claim of physical presentation.
- Before uploads, a private per-window snapshot lets `Presented::same`
  check instance bytes, surface configuration, pending image and glyph
  uploads and external rendering constraints. This comparison and trace
  writes add work. Equality describes the renderer inputs, not a screen
  pixel diff. The speed-one control shows the comparison detecting change.
- Both builds used the optimized-core dev profile on a dedicated macOS
  27.2 guest. The original fixed reader payload and binary hashes are in
  [the notes](../scripts/explorer/raw/rune-wakes/notes.txt). An initial
  local package import error and agent startup retries are retained.
  [Offline tests](../scripts/explorer/rune-wakes/test_report.py) check
  the trace joins, policy, color, quiet tail and byte-for-byte CSV
  reconstruction. Run `python3 -IB scripts/explorer/rune-wakes/test_report.py -v`.
  The [report](../scripts/explorer/rune-wakes/report.py) exposes
  `groups()`, `trials()` and `submissions()` from any working directory.
