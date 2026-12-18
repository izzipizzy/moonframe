# GPUI from mailbox acceptance to element build

The [previous measurement](window-attribution.md) combined Luau, host work,
waiting for a frame and building elements. Enable
`RUST_LOG=moonframe::interaction=trace` to separate those intervals. The
two new events read the clock inside `trace!`. Neither registers a callback,
retains input data, walks views nor requests a frame.

| Boundary | What has happened |
| --- | --- |
| `accepted` | The Hub drained a current versioned mailbox. Routing and fan-out follow. |
| `apply` → `applied` | The workspace installed the input, processed subscribers and settled Luau views. The structured `applied` includes the evaluation count. |
| [`delivery_done`](../crates/moonframe/src/app/listeners.rs) | One recipient finished forwarding effects. If `drawn > 0`, it also reported problems and called `cx.notify()`. |
| [`build_entry`](../crates/moonframe/src/app/view.rs) | GPUI entered `MoonframeApp::render`, before optional capture and profiler setup. |
| `build` → `built` | The existing plain marks bracket preparation, list synchronization, element construction and animation requests. Window cleanup, overlays, GPUI layout and paint still follow. |

Both new records carry `at_us` (Unix microseconds), `renderer="gpui"` and
the native numeric `window`. Delivery also carries `scope`, `worker`,
`dispatch`, `request`, `generation` and `drawn`. Match the accepted input
by provider and revision including worker and dispatch. The Hub origin
and GPUI window ID are different. An unversioned publication or cancelled
wake has no winning input to trace.

Build entry occurs for every main app render. Several deliveries can share
one build, and unrelated input can also cause a build. Start with the
first draw whose observed dependency matches the winner and use the last
entry for that window between delivery and the draw's `built_us`. Reject
ambiguous joins. The delivery-to-entry gap includes deferred effects,
other recipients and event-loop work as well as waiting for GPUI.

## Two inboxes

The [traced test](../crates/moonframe/src/e2e/inbox/trace.rs) and the
INFO control exercise [the same two live feeds](gpui-inbox-host.md).
The test holds left 3, drains stale left 2, drains right 2, then releases
left 3. Each winner produced one Luau evaluation, one delivery, one build
entry and one new painted scene. Each read its own 39 built rows once
with no peer reads. Left 2 stopped at `stale`. A simulated idle second
added no events, builds, evaluations, reads or scenes.

An isolated debug run yielded these wall-clock deltas in microseconds.
They illustrate the join only. The headless executor drains on demand,
tracing costs time and this run has no native presentation clock.

| Winner | Accepted to applied | Applied to delivery done | Delivery done to entry | Entry to built |
| --- | ---: | ---: | ---: | ---: |
| Right 2 | 15,033 | 385 | 81 | 8,207 |
| Left 3 | 50,979 | 103 | 679 | 18,638 |

No duplicate winner work appeared in this workload. The test checks
event order and identity without imposing timing thresholds. Direct
worker triggers have no dispatch ID. No scheduling changes were made.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 timeout 265 cargo test --locked \
  -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging \
  -- e2e::inbox::traced_delivery_to_build --exact --nocapture
```
