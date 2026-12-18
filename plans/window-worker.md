# Moving baseline replay off the window thread

15 December 2026, Apple M4 Max, macOS 27.0.1. With 128 built rows the
worker reduced median host preview work by 42%, from 7.499 to 4.356 ms.
A preview took slightly longer to finish, 7.761 ms including handoff.
Staging the candidate still took 4.169 ms on the host. Keep the two host
steps in separate event turns and measure real frames before budgeting
the remaining time.

## Paired results

[Raw nanoseconds](../scripts/explorer/raw/live/window-worker-ticket.csv).
Medians in milliseconds except the p95 column. The host total excludes
worker time. Each sum is computed per pair before taking percentiles.

| Built rows | Direct preview | Submit | Worker replay | Return and stage | Host total | Host p95 (ms) | Elapsed |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 16 | 1.166 | 0.104 | 0.596 | 0.626 | 0.727 | 0.850 | 1.328 |
| 128 | 7.499 | 0.189 | 3.383 | 4.169 | 4.356 | 4.651 | 7.761 |

Selection plus preview work on the host, in milliseconds. The threshold
is 8.33 ms. These sums model work that could compete for a frame.
The two host steps can run in different frames.

| Built rows | Preview path | Median | p95 | Over threshold |
| ---: | --- | ---: | ---: | ---: |
| 16 | Direct | 1.578 | 1.765 | 0/64 |
| 16 | Worker | 1.145 | 1.322 | 0/64 |
| 128 | Direct | 10.824 | 11.281 | 64/64 |
| 128 | Worker | 7.649 | 8.079 | 0/64 |

At 128 rows adding capture to selection and both host steps raised the
median to 8.460 ms, with 50/64 above threshold. Selection, capture and
submit alone took 4.274 ms at the median. The worker path's elapsed
preview time alone exceeded 8.33 ms in 4/64 pairs.

An [earlier run](../scripts/explorer/raw/live/window-worker.csv) before
the additional check for clamped list requests had 8/64 above threshold
for selection plus host preview work at 128 rows. Variation between runs
matters near the threshold. Compare the two paths within each run.

## What crossed the thread boundary

[Prepare](../crates/moonframe-core/src/workspace/capture/edit/worker.rs)
checks the grant and draw, then copies the mod source, serialized state,
props, stylesheet and requested list windows. The worker shares immutable
component sources, parsed Fluent resources and the already filtered app
values. It rebuilds localized formatters, bundles and the Luau VM locally.
No live VM, workspace, file loader or provider crosses the boundary.

The worker returns an opaque checked tree and observed reads. The host
checks owner, lifetime, revision, exact grant inputs and requested list
windows. A new request can clamp to the same rows without changing the
revision. The host also [rechecks the live draw](../crates/moonframe-core/src/workspace/capture/edit.rs)
including invalidation, source, state, props and strictness. Both the tree and
the read set must reproduce the capture. Only then can it stage separately
approved source through the same checks as direct preview. Text and broader
presentation changes have separate entry points. The candidate VM stays
on the installing thread so its closures survive apply and undo.

Keep jobs and replies private. Bound the queue, drop superseded work and
wake the host when a reply arrives. A host must discard replies after
session cancellation or revocation, including a later regrant of identical
permissions. Dropping a reply cannot interrupt code already executing.
The usual thread-local bytecode cache can retain source on a trusted worker
until eviction or thread exit.

## Live integration

The [private stream](window-transport.md) uses its existing I/O worker
for the first preview. One window wake prepares the job. A second wake
validates the returned result and stages the candidate. Only one request
is in flight on the stream. The [Rune test](../crates/moonframe-rune/src/tests/inbox/window_agent.rs#L517)
types between wakes and checks that the stale reply leaves the new text
intact. Direct submissions and recovery previews still run synchronously.
The measurements below isolate the core operations from stream overhead.

## Method

The [release test](../crates/moonframe-providers/src/window_agent/tests/large.rs)
uses the [indexed 10,000 conversations](window-indexed.md) and a scrolled
window. It alternates adjacent selections and runs both previews on each
capture, reversing order every two pairs. It compares complete candidate
trees, then checks selection and draft through apply and undo. Each size
has four warmups and 64 measured pairs on a persistent worker with a
one-slot channel. Median averages ranks 32 and 33. The p95 is rank 61.

```sh
cargo test --locked --release -p moonframe-providers --lib -- window_agent::tests::large::paired_worker_cost --exact --ignored --nocapture --test-threads=1
```

The direct control calls core preview synchronously. Submit includes live
validation, snapshot creation and enqueue. Replay times the worker call.
Stage includes validation on return, candidate creation and all checks.
Host sums submit and stage per pair. Wall spans submit through completion,
including channel handoff. Only the headless harness waits for the reply.
Selection and capture are separate columns. Timings exclude the window
protocol, layout, painting, apply and undo.

[Tests](../crates/moonframe-core/src/workspace/capture/edit/tests.rs)
delete source and locale files before dispatch and stall a job while
another workspace handles a message. They also cover changed grants,
input, scroll, reload, remount, unreproducible closures and rejected
candidate edits. This does not measure keyboard delivery across native
windows, first usable frame, idle wakeups or input to presentation.
