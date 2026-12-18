# Can an agent move a timestamp without opening a conversation?

Yes, in two headless hosts with an explicit layout grant. On 17 December
2026 we asked a fresh client to “Move time below the name under 280 points”
in the existing Relay sidebar. A different client requested undo after the
operator searched for a conversation and selected it. Both visits ended
with a verified load. The clients could never open a conversation.

![Measured name and time boxes](../scripts/explorer/figures/relay.png)

## Who knew what

The host knew the source, the 0 and 280 values, and the public wording.
The [Luau component](relay-runtime.md) declared the rule once. The
[test operator](../crates/moonframe/src/e2e/relay_shared.rs) located Bea
in the current synthetic view and handed the host that exact checked
row. This simulates the host side of a pick. There was no OS hit test
for that step. The client received the connection and request, with no
file, private label, row target, patch or action authority.

At 260 pt the measured width crossed the proposed breakpoint.
The [layout session](relay-offer.md) accepted one request. The host
reviewed the original and candidate on a worker, opened the
[actual inert result](relay-preview.md) and rechecked the source and
consumer before writing. After reload, the operator compared the
relative geometry and the client verified its receipt. Only the host
kept the inverse. The operator supplied synthetic provider updates to
answer the real private search and selection requests.

At 280 and 320 pt the decision would stay the same. Opening an offer
failed as intended. A separate local review still applied and reversed
the change to test for unintended consequences in those layouts.
No client received authority through that control path. The
[three-consumer test](relay-preview.md) covers the combined source
scope and stale peer rejection separately.

## Three conditions, different questions

1. The [first run](relay-native.md) used a local reviewer, a silent
   reader and an inactive GPUI test window. A [paired control](relay-idle.md)
   traced extra paints to the missing focus-out event.
2. With the simulated GPUI window active, the two
   [GPUI](../scripts/explorer/raw/relay-integrated/GPUI-silent.log) and
   [Rune](../scripts/explorer/raw/relay-integrated/Rune-silent.log)
   runs added the private layout connection. The original read-only
   peer still left one reply unread.
3. For the final [GPUI](../scripts/explorer/raw/relay-integrated/GPUI.log)
   and [Rune](../scripts/explorer/raw/relay-integrated/Rune.log) runs
   we filled a private Unix socket. The separate status worker observed
   WouldBlock on the real reply, switched to blocking mode and stayed
   unfinished through both reviews, the keyboard and selection sequence,
   and the idle test. Only then did the operator drain the socket, join
   the worker and verify the complete status reply. Layout requests used
   the same in-process submit and drain API on a separate connection.

The final [GPUI repeat](../scripts/explorer/raw/relay-integrated/GPUI-repeat.log)
and [Rune repeat](../scripts/explorer/raw/relay-integrated/Rune-repeat.log)
used the completed provider changes. All four runs agreed on [relative boxes and changed pixel counts](../scripts/explorer/relay/rows.csv)
for both hosts, three widths and two sidebar tracing settings. All four
narrow cases in the final run completed apply and undo with fresh
clients. All eight wider cases refused the offer and passed the local
control. GPUI painted twice during focused blinking, then zero times
during two virtual seconds after blur. Rune reported no commits, views
or pending deadline at settled idle. GPUI compared whole images from
separate renders. Rune compared the live list region offscreen. Compare
each image pair within its own host. The static search field shifted the
preview up 7.5 pt on GPUI and 9 pt on Rune. Neither host measured display
presentation. The debug input timers include forced settling.

## Replay and limits

Use the [native commands](relay-native.md#reproduce) to repeat the
blocked-writer case. The saved logs retain test records and the result
line, excluding build paths. From the repository or the extracted kit,
run these checks without starting a window.

```sh
python3 -B scripts/explorer/relay/test_report.py
python3 -B scripts/explorer/benchmark_archive.py --replay
```

A second agent [adopted the preview API in Accordion](relay-transfer.md).
That establishes another component case. A human author still needs to
try this without coaching. Visible native accessibility, input methods
and physical display latency require separate tests. Shipping Relay
keeps the original inline default and has no automatic edit service.
