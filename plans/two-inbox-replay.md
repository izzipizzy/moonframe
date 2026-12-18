# When revision 2 is stale in only one inbox

December 14, 2026. Follow-up to [the Explorer race](revision-replay.md).

Two inboxes share the same list ID, action name, row IDs and contact
labels. One selects the conversation that the other holds under its
keyboard cursor. Both workers have published revision 2. The left inbox
asks for revision 3 before either notification is drained. Which answers
can the workspace use?

[The recording](../scripts/explorer/raw/two-inbox.json) shows the right
answer arriving while the left replacement is held. Left keeps its
initial view. Its revision 2 fails the actual mailbox freshness check.
Right accepts revision 2. After releasing left, the right view stays
unchanged, down to its history length and source read count.

| Observation | Left | Right |
| --- | --- | --- |
| Requests that caused draws | 1, 3 | 1, 2 |
| Rows prepended by winner | 1 | 2 |
| Logical range before | [50000, 50007) | [50002, 50009) |
| Logical range after | [50001, 50008) | [50004, 50011) |
| Top thread and inset | 50000 + 11 points | 50002 + 23 points |
| Selected thread | 50004 | 50006 |
| Focused thread | 50002 | 50004 |
| Rows read for apply and reposition | 65 | 66 |

## What the replay does

The [driver](../crates/moonframe-docs/examples/inbox.rs#L70) mounts
two copies of [one Luau mod](../crates/moonframe-docs/examples/inbox/owner.luau)
in one fresh workspace. Each uses the real conversation-list and an
independent virtual topic starting at 100,000 rows. The recording supplies
the starting rows and three prepend counts in order (left superseded,
right, left winner). Each run regenerates those synthetic topics with
[two Latest workers](../crates/moonframe-docs/examples/inbox/feed.rs#L63)
and Publish::Latest handles. A channel gates the successor so replacement
cannot conceal a broken stale check. No timing assumptions or live inbox
are needed. The harness drives feed updates separately from row clicks.

The [viewport adapter](../crates/moonframe-docs/examples/inbox/pane.rs#L104)
keeps the top semantic ID and its fractional-row offset. Reusing the old
index would leave the selected ID intact but scroll the content under
the reader. After publication it finds that ID in the rebuilt window,
uses RowHeights to restore the offset and asks for the shifted window.
The existing row refresh builds just the entering tail. Comparing all
seven visible references, the 384-point logical viewport, requested and
built ranges, stored selection and highlighted row catches different
failures. The bounded search fails if the anchor has left the window.
Larger changes need a provider lookup by ID or an explicit fallback.

A semantic click queues one open effect per owner. The driver checks
outbox destinations at all three checkpoints, then drains once and checks
the exact order, senders, targets and payloads. No effect is executed.
It separately activates each saved Luau cursor against the replacement
rows and checks the resulting effects. A left reference fails in the
right tree even though both lists contain the same thread.

## Finding the smallest replay

Capture freezes the top-level Luau component catalogue in a temporary
app. [Slot::loaded_components](../crates/moonframe-core/src/workspace/slot.rs#L67)
reads the existing per-VM cache on demand. It includes dynamic and nested
uses since load. It adds no per-frame instrumentation. Both owners used
conversation-list, avatar and count-bubble. The [source manifest](../crates/moonframe-docs/examples/inbox/sources.rs)
binds each name to a digest of the exact bytes copied, plus separate
digests for the shell and two generated mounts. Isolated replay reads
only the named component files, checks their identities before opening
the workspace and compares the entire regenerated record, including
each VM's loaded set. Both paths normalize CRLF to LF before copying
and hashing Luau, so a checkout on Windows can replay the same fixture.
There is no fallback to a user layer.

The 7,342-byte fixture contains synthetic IDs, numeric inputs, observations,
component names and fingerprints. Input reads stop at 32 KiB plus one
overflow byte before parsing. The pretty-printed record also has to fit.
This is a trusted local fixture. FNV detects accidental drift and provides
no authentication. It covers this scenario's Luau files. The generator,
VM, implicit styles, compiled features and unexecuted paths remain outside
that guarantee. Keep other captures private until reviewed.

## Cost of the same observations

One release executable ran full, isolated, isolated, full on arm64 macOS
27.0.1 with Rust 1.100.1. Each batch kept sample zero on disk and used
the next 30. [Raw microseconds](../scripts/explorer/raw/two-inbox.csv),
[generated tables](interaction-measurements.md#two-inboxes-offline-release-replay)
and [commands](../scripts/explorer/README.md#two-inbox-replay) accompany
these pooled milliseconds. The executable SHA-256 was
`c27218bcda7c972bdb5a539d568cee5b7e958d1e647eb4aa4922aa379951d343`.
Work started at 25c9babf. The shared branch advanced to 2ff3d2a3 during
the experiment without changing the inbox sources.

| Interval | Full median | Isolated median | Full p95 | Isolated p95 |
| --- | ---: | ---: | ---: | ---: |
| Replay | 172.9030 | 40.5045 | 187.326 | 41.997 |
| Both applications and viewport adjustments | 6.1420 | 6.2310 | 6.615 | 6.552 |

Replay includes copying and hashing sources, catalogue loading, both real
workers, all actions, tracing, checks and temporary workspace cleanup.
Timing starts after JSON decoding. The second interval sums two separate
calls from workspace installation through repositioning, excluding mailbox
drain and subsequent inspection. The smaller catalogue saved time in the
overall replay. The apply medians were close. These results cannot predict
input latency or frame rate. The earlier single-inbox and Explorer controls
use different workloads and remain separate.

## What still needs a host

This exercises shared core. Neither GPUI nor Rune ran a window. Focus is a
Luau cursor, scrolling is driven by the example and visible ranges come
from shared row geometry. Verify native focus ownership, scroll handles
and the first frame containing each winner in both hosts. Carry an
interaction ID from input through worker acceptance to window and frame,
including worker lifetime across restarts. Record source origins across
layers before generalizing isolation. No new live permissions, scheduling
changes or language features were needed.

The [native follow-up](native-inbox-attribution.md) exposed two real
viewport failures, verified focus and painted content in both hosts,
and separates what remains to measure on a display.
