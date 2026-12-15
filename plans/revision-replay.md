# When the right answer arrives too late

December 14, 2026. Follow-up to [the interaction postmortem](interaction-postmortem.md).
The experiment exercises the [seven framework recommendations](semantic-runtime.md#seven-recommendations-in-implementation-order)
through real Luau actions, a native worker, a bounded list and an offline replay.

## What failed

A worker can finish the right answer for request A, publish it and wake the
window. Before the window drains the message, somebody types B. The worker
already checked cancellation. A is sitting in a mailbox. A latest-only
mailbox previously returned the last completed value, even if its input
was obsolete and B was still computing. A view that compares filter text
might hide that answer, but another consumer of the same topic could use it.

A second issue followed immediately. If the worker remembers A as published
and B produces identical data, suppressing B can now leave the UI without
either result. We needed to distinguish acceptance from enqueueing.

The first live attempt also failed with `expected revision 1, got Some(9)`.
The fixture had just created 128 files. Watcher callbacks can arrive after
the watch starts. Counting work as user actions made the trace untrustworthy.
The [saved example](../scripts/explorer/raw/filter-race.json) shows requests
1 and 4 answered at generations 11 and 14. The workspace cache calls the
last change revision 12. All three counters are useful for different reasons.

## What changed in Moonframe

- A [replaceable worker](../crates/moonframe-providers/src/latest.rs#L65)
  assigns a request and generation starting at one. An explicit update
  advances both. A file notification or fallback refresh invalidates the
  generation while retaining the current request. These numbers belong
  to one job lifetime. A restart can reuse them. The files worker combines
  inputs from several owners, so its request identifies the latest change
  to that combined input.
- [A versioned publication](../crates/moonframe-providers/src/publication.rs#L23)
  carries the clock and stamp with the payload through replacement. The
  foreground takes the packet, releases the mailbox lock and checks the
  generation. An invalid or dropped worker yields no value. Otherwise the
  host acknowledges it. Only an acknowledged prior result can suppress
  an identical refresh. Ordinary providers keep their existing policy.
  This guarantee ends at the freshness check. A newer edit can always
  arrive afterward. Acceptance does not imply the user saw the answer.
- [GPUI](../crates/moonframe/src/app/hub.rs#L447) fans that accepted
  value and stamp out together and preserves both for new windows.
  [Rune](../crates/moonframe-rune/src/lib.rs#L492) ignores stale wakes
  without reporting a change. [The workspace](../crates/moonframe-core/src/workspace.rs#L515)
  keeps the stamp outside Luau data and attaches it to a traced draw
  whose first invalidation was that app key. An equal value can be accepted
  without another draw. Unversioned data and removal clear the stamp.
  Multi-input views still report the first cache miss only.
- [List inspection](../crates/moonframe-core/src/view_access.rs#L27)
  reports total, requested and built ranges without fetching another row.
  Both renderers also emit optional viewport measurements with the
  `moonframe::lists` target. This is read-only debugging. It adds no
  timer, remote control channel or new permission. GPUI's existing
  view capability exposes the structured fields within its normal scope.
  Rune exposes the core view tree and trace, without a new RPC service.

A deterministic unit test holds B inside the worker while the foreground
takes A. A second test replaces A before the drain and checks that data
and stamp travel together. A [Rune window test](../crates/moonframe-rune/src/tests/explorer.rs#L208)
checks that a stale wake leaves the view untouched. A [GPUI window test](../crates/moonframe/src/e2e/view_access.rs#L115)
reads a large list without causing another evaluation. The
[core test](../crates/moonframe-core/src/tests/semantic.rs#L384) distinguishes
the latest installed stamp from the one that caused a draw.

## The three edits

The [race](../crates/moonframe-docs/examples/explorer/race.rs) starts with
128 synthetic files. Reveal row 128, select sample-127.txt through its
semantic reference, discover the textbox, and dispatch its actual change
message for each fill. Hold the first filter notification until all three
inputs have reached the provider. The worker remains free to run.

| Request | Input | Observation |
| ---: | --- | --- |
| 1 | Initial directory | Row 128 selected, one row built at offset 127 |
| 2 | sample | A real notification is waiting for the host |
| 3 | sample-1 | May replace pending work or finish before the next edit |
| 4 | sample-127 | One row at offset zero, same logical selection |

The capture verifies no previous list stays in the semantic tree during
the pending queries. It requests the first window as a host would, takes
the current result and verifies both the highlighted row and stored
selection. Only requests 1 and 4 appear in the traced app-key draws.
The fixture deliberately supersedes 2 and 3. It makes no claim about
exactly which instructions ran for 3.

The directory is gone on replay. The new workspace uses the current mod
and icon component with a source fingerprint. Both topic snapshots restore
virtual rows, including filtered matches. Replay reissues the edits and
compares the emitted provider requests, initial and final list windows,
selection, draw reasons and accepted request sequence. It repeats the
observed UI transitions without simulating thread timing. The actual
worker race runs during capture and in the mailbox tests.

The 64 KiB serialized record budget is specific to this fixture. Paths
are replaced with /fixture, names are generated, and the source checksum
detects drift only. This is not a general sanitizer. A normal v1 capture
can still contain real names and paths. Do not distribute it unreviewed.

## Why replay was slow

The first [exploratory run](../scripts/explorer/raw/race-first.csv)
spent about 200 ms replaying a small interaction. The existing CLI created
a hosted workspace with the toolbox and editor available. This scenario
never opens the editor. We tried a fresh temporary app containing just
the real Explorer source, the file-icon component and the mounting shell.
Both executables replayed each other's recordings to the same final answer.
This establishes equivalence for the recorded observations only. The
isolated app omits the full stylesheet, editor, surrounding mods and native
layout. Keep the full workspace for scenarios needing those dependencies.

We compared release builds on the same Mac in full, isolated, isolated,
full order. Each batch ran 31 times, retaining warmup zero on disk and
excluding it from the table. The 60 warm results per setup yield these
milliseconds. The full and isolated executables are identified in
[the build manifest](../scripts/explorer/raw/builds.sha256).

| Interval | Full median | Isolated median | Full p95 | Isolated p95 |
| --- | ---: | ---: | ---: | ---: |
| Offline replay | 199.1865 | 3.5215 | 209.378 | 4.046 |
| Last edit to apply | 0.8550 | 0.1495 | 1.021 | 0.189 |

Replay includes fresh workspace creation, source reads, virtual row
restoration, re-execution, verification and temporary workspace cleanup.
It starts from decoded JSON. It excludes command startup, compilation and
the original live capture. The last-edit interval includes field discovery,
dispatch, recording the intermediate observation, worker delivery and
workspace application. It excludes presentation. The roughly 56.6-fold
replay improvement applies only to this development workflow.

The later independent check of stored selection avoids mistaking a search
cursor for a preserved selection. A [separate validation batch](../scripts/explorer/raw/race-validated.csv)
with that check measured 3.4765 ms median replay. It is excluded from
the matched comparison.

The [raw data](../scripts/explorer/raw/) includes race-full, race-isolated
and their -b batches, plus inbox-prior and inbox-current in both orders.
The [generated tables](interaction-measurements.md) include all paired
runs. At 100,000 conversations, publishing to an unversioned virtual
topic measured 2.7715 ms before and 2.7495 ms after. At 10,000 it moved
from 2.797 to 2.866 ms. The direction varies. Both fetched exactly 64
rows per window. This control covers core publication with tracing off,
excluding rendering and worker execution. No new Finder or physical
screen result was collected. [Reproduction instructions](../scripts/explorer/README.md)
include a patch to recreate the full workspace setup.

## Next decision

Use the same protocol on a conversation inbox with two independent
instances and an insertion above the selection. Capture the viewport
anchor, focus and pending effects separately from the view data. Derive
the minimum component set from actual dependencies and fail closed on
missing sources. Add causal links before the provider receives a request
and after a host accepts it, including the frame and window identifiers.
Use an opt-in inspector before extending live agent permissions.
No upstream scheduling change or new authoring language is indicated.

[The two-inbox experiment](two-inbox-replay.md) follows this decision
through shared core, including the remaining native host work.
