# Where the two-inbox replay spends time

14 December 2026. Follow-up to [the offline race](two-inbox-replay.md)
and [the window experiment](window-attribution.md). This runs two real
Latest workers and two Luau inboxes in one headless workspace. The
[fixture](../scripts/explorer/raw/two-inbox.json) supplies synthetic
100,000-row virtual topics. The benchmark never opens a window.

## Physical release run

Apple M4 Max, macOS 27.0.1, Rust 1.100.1, e71c10ef plus the example
changes in this worktree. One release executable ran full, isolated,
isolated, full. Each batch kept sample zero in the CSV and used the
following 30 observations. Full copies the complete component catalogue.
Isolated copies the three components in the recording. Each replay starts
a fresh workspace. The executable SHA-256 was
`a14d10bd0d0e702cd96c1c6a7523fa94fe68ef2dc9487ab1d4255330436388e0`.

In the [repeat](../scripts/explorer/raw/inbox-stages.csv), the two full
view builds together accounted for a median 95.84% of paired apply time
in full and 96.31% in isolated, computed per replay.
A useful next measurement is inside the view build, separating Luau
evaluation, component construction and conversion of the resulting tree.
This workload gives no reason to change scheduling.

Each cell gives median / nearest-rank p95 in ms for the repeat, with
60 warm observations per catalogue.
Totals and ratios come from individual rows before aggregation.

| Interval | Full | Isolated |
| --- | ---: | ---: |
| Prepare sources | 31.492 / 40.044 | 0.796 / 0.990 |
| Open workspace | 103.554 / 111.950 | 1.861 / 2.198 |
| Initial state | 25.733 / 27.310 | 25.316 / 26.538 |
| Right apply | 3.398 / 3.595 | 3.334 / 3.585 |
| Right full view | 3.219 / 3.413 | 3.186 / 3.405 |
| Right row refill | 0.116 / 0.127 | 0.114 / 0.132 |
| Right other | 0.056 / 0.080 | 0.037 / 0.052 |
| Left apply | 3.232 / 3.428 | 3.248 / 3.427 |
| Left full view | 3.128 / 3.298 | 3.156 / 3.319 |
| Left row refill | 0.057 / 0.072 | 0.058 / 0.069 |
| Left other | 0.046 / 0.074 | 0.034 / 0.045 |
| Paired apply | 6.601 / 6.955 | 6.602 / 6.975 |
| Entire replay | 186.934 / 211.276 | 42.446 / 44.349 |

Worker and delivery intervals below use **microseconds**, same statistics.
Delivery spans schedule, publish and notify. Drain is separate.

| Interval | Full | Isolated |
| --- | ---: | ---: |
| Stale request to receipt | 15.708 / 31.959 | 16.084 / 25.792 |
| Reject stale | 0.458 / 0.708 | 0.459 / 0.875 |
| Right request to receipt | 9.500 / 19.959 | 9.041 / 19.750 |
| Right drain | 0.125 / 0.250 | 0.125 / 0.250 |
| Left gate release to receipt | 12.792 / 22.208 | 11.646 / 20.666 |
| Left drain | 0.208 / 0.458 | 0.229 / 0.417 |

The [first run](../scripts/explorer/raw/inbox-stages-contended.csv)
had a full paired apply median / p95 of 6.763 / 16.885 ms and isolated
6.558 / 7.010 ms. The two full batches alone had p95 of 25.235 and
6.881 ms. We repeated with coordinated builds paused and the same
executable. A compiler was still active at the start of the repeat.
Neither run controlled machine load. Keep them separate. The data
cannot attribute the first run's tail to catalogue size or prove a
speedup. Sub-microsecond values are sensitive to clock and probe cost.

All 248 rows passed the time identities and counter checks. Each right
winner was revision 2 with 66 reads, each left winner revision 3 with
65. Each trace added exactly one successful owner-key draw from the
expected live worker and one successful row refill. The regenerated
fixture matched throughout, including top threads 50000 and 50002 at
11 and 23 points, visible references, focus, selection, untouched peer
and effect ordering. Release capture also matched byte for byte.

## Reproduce

Run from the repository root with the original fixture and components.

```sh
cargo build --locked --release -p moonframe-docs --example inbox
bin=target/release/examples/inbox
file=scripts/explorer/raw/two-inbox.json
"$bin" capture > /tmp/inbox-capture.json
cmp "$file" /tmp/inbox-capture.json
"$bin" replay "$file"
"$bin" stages "$file" > /tmp/inbox-stages.csv
cargo test --locked -p moonframe-docs --example inbox
```

The existing `bench` CSV remains in microseconds. The new
[stage samples](../scripts/explorer/raw/inbox-stages.csv) use elapsed
nanoseconds from Rust Instant. They include preemption, blocking, clock
reads and instrumentation. These are wall intervals on a physical Mac.
They cannot establish thread CPU usage, native event-loop latency,
paint time or a frame budget.

## Reading the columns

Read each row in order. Exclude the nested `view_ns`, `rows_ns` and
`other_ns` for each owner and both totals. The remaining nanosecond
columns sum exactly to `replay_ns`. JSON decoding and CSV output are
outside the timer.

* Validation covers fixture checks and recipe parsing. Preparation copies
  and hashes sources. Open loads the workspace. Initial includes starting
  both workers, accepting both first revisions, positioning, selection,
  focus and initial checks.
* For stale left 2 and winning right 2, schedule runs from just before
  updating the trigger to the worker's build closure. For left 3 it runs
  from sending the gate release to resuming inside the closure. That
  sample measures a different operation. Publish covers creating the
  lazy source, checking freshness and publishing up to entry into the
  notification callback. Notify includes sending the event through the
  channel and receiving and matching it on the driver thread.
* The two check intervals include recording worker timestamps and checking
  counters. After receiving right 2 the driver requests left 3, then
  drains and rejects left 2. Left 3 cannot publish until after the right
  apply and the intermediate observations (`during_ns`). This intentional
  overlap makes request-to-accept misleading as a scheduler measurement.
* For each winner, pre-drain includes reading the history length. Drain
  takes the mailbox and checks the revision. Install runs
  `Workspace::set_host_input`. Restore finds the semantic anchor, restores
  its inset and shifts the list window. The two installs and two restores
  sum to `apply_pair_ns`. Final verification and cleanup include checking
  the peer, exercising effects and focus, rebuilding and comparing the
  record, and dropping the workspace and temporary directory.
* Each install contains one traced app-key view build. Each restore
  contains one traced row refill. Other is install plus restore less those
  two trace durations. It includes shared workspace work, anchor lookup
  and measurement overhead. The trace cannot separate those further.
  The draws column counts full evaluations returned by install. The reads
  column counts source rows requested through the winner observations.
