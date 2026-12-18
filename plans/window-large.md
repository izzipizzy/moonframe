# How much input time does a live preview leave?

On 15 December 2026, ordinary row selection stayed under 8.33 ms in all
320 pairs. With 10,000 records and just 16 rows built, **selection plus
preview exceeded 8.33 ms in 15 of 64 pairs**. At 128 built rows both
large cases exceeded it every time. These are synchronous work budgets.
There was no display attached to the test and no count of dropped frames.

## Release results

Apple M4 Max, macOS 27.0.1, Rust 1.100.1, one test thread. Each cell gives
**p50 / p95 / max in ms** followed by **(samples over 8.33 ms)**. Each
percentile uses the nearest rank, positions 32 and 61 of 64 sorted values.
The machine was shared. Builds were coordinated for this run.

| Records | Built | Ordinary selection | Preview alone | Selection + preview |
| ---: | ---: | ---: | ---: | ---: |
| 128 | 16 | 0.440 / 0.506 / 0.535 (0) | 1.302 / 1.549 / 1.643 (0) | 1.741 / 2.032 / 2.144 (0) |
| 1,000 | 16 | 0.459 / 0.553 / 0.608 (0) | 1.959 / 2.265 / 2.279 (0) | 2.418 / 2.718 / 2.810 (0) |
| 10,000 | 16 | 0.463 / 0.564 / 0.720 (0) | 7.374 / 8.161 / 8.503 (2) | 7.804 / 8.711 / 8.991 (15) |
| 1,000 | 128 | 3.430 / 3.711 / 3.924 (0) | 8.357 / 8.855 / 9.599 (38) | 11.792 / 12.456 / 13.608 (64) |
| 10,000 | 128 | 3.418 / 4.240 / 4.400 (0) | 14.140 / 14.760 / 15.591 (64) | 17.606 / 18.965 / 19.333 (64) |

[Raw pairs](../scripts/explorer/raw/live/window-large.csv) and
[all phase statistics](../scripts/explorer/raw/live/window-large-summary.csv)
use nanoseconds. Compare unrounded samples strictly above 8,330,000 ns.

## What to optimize first

Target **preview replay and staging**. At 16 built rows, going from
1,000 to 10,000 records added 5.41 ms to median preview. Ordinary
selection changed by less than 0.01 ms. The [transaction](../crates/moonframe-core/src/workspace/capture/edit.rs)
replays the original and stages the candidate. [Each VM](../crates/moonframe-core/src/module.rs)
evaluates the top-level Luau that builds the entire table. Virtualizing
rows bounds tree construction but still pays for those tables. At 1,000
records, widening the window from 16 to 128 added another 6.40 ms to
median preview. Apply took at most 0.017 ms across all cases.

First try moving isolated baseline replay off the UI thread using an
owned snapshot and rechecking the live revision, grant and list window
before using the result. Keep the replay verdict mandatory. Measure that
phase separately before committing to a VM handoff design. These timings
include both VMs and validation and cannot attribute exact shares. A
mod can also defer building offscreen records. The fixture models
module-local data like the inbox demo. Large serialized state, provider
input and cold compilation need separate measurements.

## What ran

The [test](../crates/moonframe-providers/src/window_agent/tests/large.rs)
opens two independent hosted workspaces with the production
[conversation list](../app/components/conversation-list.luau). Each
synthetic inbox holds real Luau records. A fixed list window centered
halfway down the list builds 16 rows (1,024 logical pixels at 64 per
row) or 128 for stress. Scrolling into place happens before sampling.
Four warmup pairs precede each set of 64. Selection alternates between
the draft and its neighbor. Each target runs equally often first on the
ordinary and edited sides.

- `baseline_ns` and `input_ns` time the same built row's actual message
  through `Workspace::send`, including Luau update and redraw on the
  ordinary and edited sides respectively.
- After the edited side's selection, a fresh approved agent picks the
  current draw. `pick_ns` times capture. Preview changes one draft string.
  Preview, apply and undo each time `drain_live` with a queued request.
  The test checks status, revisions, redraw decisions, changed text count,
  verification verdicts, selected row, built range and actual text. Any
  failure stops the run. All warmups and samples passed.
- `input_preview_ns` sums input and preview within each edited sample.
  `delta_ns` subtracts its paired ordinary selection. `total_ns` also
  includes pick, apply and undo. These sums model work sharing a budget.
  The operations are separately timed and can land in different frames.
  Agent setup, submission, status, verification, checks, transport, native
  event routing, layout, paint and presentation are outside the timers.

## Reproduce

From the repository root, run the ignored benchmark separately from
the ordinary two-selection regression test.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
log=$(mktemp)
cargo test --locked --release -p moonframe-providers --lib -- \
  window_agent::tests::large::preview_under_input --exact --ignored --nocapture --test-threads=1 \
  > "$log" && grep -E '^(case|large),' "$log"
```

The [paired follow-up](window-indexed.md) tests the cost of creating
records on demand at both window sizes.
