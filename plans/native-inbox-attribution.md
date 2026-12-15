# What actually stayed on screen?

14 December 2026. Follow-up to the [two-inbox replay](two-inbox-replay.md).
The framework question was whether stable Luau IDs, latest-only delivery
and a bounded row window are enough for a native view to keep its place.

**The state could be right while the scene was wrong.** We kept both
selected conversations and both cursors in shared core. In GPUI a reader
still moved back by two conversations. In Rune the expected row existed
in the tree but interpolation placed its label millions of points outside
the viewport. Checking the view tree alone missed both failures.

## Reproduce the failure, then share the fix

We exercised the same conversation component in two native test runtimes.
Each pane has 100,000 rows, its own worker and the same list ID, action
and conversation IDs as its sibling. Hold the left worker's third result,
drain the obsolete left notification, then let right 2 and left 3 arrive.
Keep the right pane focused and verify activation in each pane separately.

| Observation | Before | After |
| --- | --- | --- |
| GPUI right avatar at y = 9 in pane | thread 50000 | thread 50002 |
| Rune left label y on distant refill | −3,043,859.5 pt | 155 pt |
| Rune right scroll offset after two prepends | 3,200,151 pt | 3,200,279 pt |

The [GPUI journal](gpui-inbox-host.md) and [Rune journal](rune-inbox-host.md)
give the reproductions and evidence at each boundary. The
[first paint records](../scripts/explorer/raw/inbox-paint.log) came from
separate processes. Their frame numbers count different events. Comparing
17 against 16 would tell us nothing about latency.

Both adapters and the offline replay now use the
[same anchor lookup](../crates/moonframe-core/src/node/list_scroll.rs).
An explicit key takes priority. Otherwise use an unambiguous action and
ID on a built row, scoped by the host to its mounted list. Scan only
materialized rows, with no provider calls or temporary vector of keys.
For semantic anchors both hosts require growth and the corresponding
index shift. Missing, ambiguous or distant targets give no adjustment.
This is a local consistency check, not proof of every mutation in a
provider. Rune currently limits this correction to direct latest-only
virtual lists in the main window with uniform row heights. GPUI retains
its existing explicit-key fallback for large prepends.

## Which input did the view use?

1. Each provider manager numbers sends, including programmatic sends.
   The enqueue trace ties a dispatch to a sender, provider and optional
   origin window. During synchronous native receive, a new Latest request
   inherits that dispatch. A watcher invalidation keeps the request and
   advances its generation. Startup and direct worker updates have no
   manager dispatch. Work moved to another thread before requesting a
   job cannot inherit this thread-local context.
2. Each Latest worker owns one thread. Rust's [ThreadId](https://doc.rust-lang.org/std/thread/struct.ThreadId.html)
   distinguishes worker lifetimes in a process even when both start at
   request 1, generation 1. The mailbox keeps that identity with the
   winning data. The renderer installs them together. Process-local IDs
   stay out of the portable recording and Luau messages.
3. With tracing enabled for a mount, a successful full view evaluation
   saves its directly read versioned inputs. An equal publication can
   replace the workspace revision without rebuilding anything. A cache
   hit or a list refill keeps the original attribution. Unknown reads,
   built-in keys and disabled traces make no claim. A dependency alone
   cannot establish that a specific row reached paint.
4. The [Explorer click test](../crates/moonframe-rune/src/tests/explorer.rs)
   waits for a real files publication without polling, drains through Rune
   and verifies the resulting Open, Close and Open labels with the traced
   worker and dispatch. In the two-inbox tests the workers are controlled
   directly. Synthetic colors in GPUI and clipped preview glyphs in Rune
   independently identify the painted content. Neither probe schedules work.

## Cost of the shared changes

Release builds on the same Apple M4 Max, macOS 27.0.1, Rust 1.100.1,
before at `350b4fab` and after integrating the shared anchors and input
tracking. Both produced byte-identical offline observations. We kept the
[executable hashes](../scripts/explorer/raw/builds.sha256),
[496 raw samples](../scripts/explorer/raw/host-attribution.csv) and
[generated table](interaction-measurements.md#view-attribution-and-shared-anchors-offline-release-replay).
An initial trial preceded consolidation of the anchor code. The table
uses the complete rerun after consolidation.

Each cell below is milliseconds for applying both winners and restoring
the viewports. There are 120 warm observations per build and catalogue.

| Catalogue | Before median | After median | Before p95 | After p95 |
| --- | ---: | ---: | ---: | ---: |
| Full | 6.4495 | 6.4335 | 6.893 | 6.858 |
| Isolated | 6.4815 | 6.4525 | 10.452 | 6.884 |

The full replay median went from 179.1065 to 179.2285 ms, isolated from
42.0735 to 42.1095 ms. The isolated baseline's two apply batches had p95
14.013 and 6.563 ms. Other builds ran on this machine during development.
The small median differences and unstable tail do not establish a speedup.
These timings exclude native rendering and input delivery. The 8.33 ms
display budget remains unverified.

## Next experiment

Follow one real user input through dispatch, acceptance, a content marker,
submission and independent screen observation in the same run. Include
two windows and restart one worker halfway through. Keep the probes
passive and opt-in. Rune's existing Drawn callback can identify main
window submissions. The [optional GPUI patch](../scripts/explorer/upstream/README.md)
observes return from platform draw. Neither proves scanout. No additional
upstream dependency, live permissions or language changes were needed.

The [two-window follow-up](window-attribution.md) records the live
experiment, the failed pilot and the stale process mailbox it uncovered.
