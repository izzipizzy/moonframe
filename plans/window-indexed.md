# Avoid constructing offscreen conversations during preview

15 December 2026, Apple M4 Max, macOS 27.0.1. The [first workload
study](window-large.md) showed a 5.41 ms increase in median preview time
when only the number of records changed. Each fresh VM constructed all
10,000 records before drawing a single row. The next experiment changed
the Luau data source and kept the component, window and edits the same.

## Results

[Raw samples in nanoseconds](../scripts/explorer/raw/live/window-indexed.csv).
The last three columns measure the sum of selection and preview in each
sample. The budget is 8,330,000 ns. Times are milliseconds.

| Rows built | Source | Median preview | Median sum | p95 sum | Over budget |
| ---: | --- | ---: | ---: | ---: | ---: |
| 16 | Eager | 7.158 | 7.657 | 8.442 | 8/64 |
| 16 | Indexed | 1.253 | 1.726 | 2.018 | 0/64 |
| 128 | Eager | 14.623 | 18.245 | 19.412 | 64/64 |
| 128 | Indexed | 8.367 | 12.001 | 12.876 | 64/64 |

The 16-row median sum fell 77.5%. Median selection alone went from 0.457
to 0.475 ms. Creating records on demand helps most when a fresh VM starts.
The earlier study recorded 15/64 over budget in a separate eager run.
Use the 8/64 control from the same paired experiment for this comparison.

## Method

The [release test](../crates/moonframe-providers/src/window_agent/tests/large.rs)
keeps the source local to the module. A component using a stable list ID
can ask for the count and fetch individual rows by index.

```luau
local rows = setmetatable({}, {
    __len = function() return count end,
    __index = function(_, i) return makeRow(i) end,
})
```

Use this for cheap deterministic lookups. Iterating the raw table or
serializing it as state would lose the generated rows. The change lives
in the experiment. Existing apps still choose their own data source.

Two real workspaces alternate execution order every two iterations and
select adjacent conversations in a scrolled list. Each window size gets
four warmups and 64 measured pairs. The test compares the checked rows
including actions before the loop and after each complete cycle. It also
checks the selected row, draft, revisions and verification verdicts during
the transaction. Median averages ranks 32 and 33. The p95 is rank 61.

```sh
cargo test --locked --release -p moonframe-providers --lib -- window_agent::tests::large::paired_indexed_source_cost --exact --ignored --nocapture --test-threads=1
```

These are sums of synchronous work. Pick, apply and undo are recorded
separately. Transport, layout and display time are excluded. At 128 rows
even indexed preview alone crossed the budget in 34/64 samples. Next,
measure baseline replay and candidate staging separately, then try moving
isolated replay to a worker. Reject results when the grant, generation,
revision or list window changes while work is pending.
