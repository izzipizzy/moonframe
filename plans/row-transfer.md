# Can the next view own the previous row?

14 December 2026. The [last experiment](checked-rows.md) avoided
revalidating an immutable row but still cloned the entire Rust subtree
on each hit. Moving those subtrees cut the median two-inbox update by
**28.9%**. A second, much smaller row in Commonplace shows where that
conclusion stops generalizing.

[Raw samples and hashes](../scripts/explorer/raw/transfer) · [All distributions](transfer-measurements.md) · [Reproduction](../scripts/explorer/README.md#row-transfer-and-a-third-workload)

## The failure that dictates the design

Suppose row 1 is reusable, but evaluating row 63 throws. Moonframe must
keep drawing the last good view. Taking row 1 as soon as we see it would
leave a hole. There is also a softer failure. A later invalid field can
replace an entire ancestor with a problem node while the rest of the new
view still succeeds.

The [reader](../crates/moonframe-core/src/node/read/reuse.rs) now records
the old offset and new index, charges the original node budget and puts a
temporary spacer in the pending tree. It consumes each identity at most
once per list. A duplicate result goes through normal validation. After
the root succeeds, it finds the surviving lists, checks every destination,
then swaps the rows. No callback runs between validation and the swaps.
A failed draw leaves old nodes intact and discards reuse evidence. The
next successful draw can establish new evidence.

We visit lists outside row bodies, the same scope that owns retained
builders. This matters when a scoped scroll introduces a nested list
with the same ID as a sibling. Tests compare child allocation addresses
through reordering and failed draws, exercise that collision, check exact
overflow paths, reload colors, and scroll using the latest closure.
The [immutable-tree rules](checked-rows.md#what-the-runtime-trusts) and
128-identity limit still apply. No new Luau API or renderer change.

## Paired replay

On one M4 Max running macOS 27.0.1 we alternated release builds from
1b1253bf with that archive plus the changed core. Both opt into the same
conversation component. The two captures and both instrumented copies
were byte-identical. Each warm observation comes from a fresh process.
Four batches alternate the starting build by sample and use full,
isolated, isolated, full catalogue order. Sample zero stays in each CSV
and is excluded from the summaries. Other machine activity was uncontrolled.
The [separate renderer run](frame-work.md) finished before these timings.

| Median / nearest-rank p95, ms | Clone | Transfer |
| --- | ---: | ---: |
| Full initial | 17.3005 / 18.124 | 17.0321 / 17.953 |
| Full pair including anchor refill | 1.2170 / 1.427 | 0.8655 / 1.063 |
| Views within full pair | 0.9690 / 1.131 | 0.6354 / 0.761 |
| Isolated pair | 1.1864 / 1.370 | 0.8509 / 0.974 |
| Explorer selection, fresh rows | 0.9706 / 1.383 | 1.0034 / 1.326 |

Transfer won 58 of 60 matched updates in each catalogue. The slower
full maximum (2.133 vs 1.666 ms) stays in the record. The median share
of full apply spent in views fell from 79.48% to 72.73%. The Explorer
control moved in opposite directions at median and p95. It gets no
claimed speedup. These clocks end in the workspace, before native
rendering. The initial stage is a different workload from steady state.

### Where the allocations went

Six warm full samples per separately counted binary. The outer counters
cover both calls to `set_host_input`, including the final swaps, before
anchor refill. Nested counters start after the row callback and stop
before the final swaps. Timings above use uninstrumented builds.

| Median per pair | Clone | Transfer |
| --- | ---: | ---: |
| Rust allocations | 8,639 | 2,647 |
| Reallocations | 273 | 281 |
| Requested bytes | 2,308,195 | 443,105 |
| Nested allocations | 6,678 | 680 |
| Nested requested bytes | 1,982,080 | 110,798 |

Whole installs requested 80.8% fewer bytes, with eight extra reallocations.
The counters include new sizes on reallocation and only see successful
Rust global allocator requests on this thread. They cannot measure live
heap, Luau allocations or RSS. In the separate owner VM experiment all
eight after-GC endpoints matched across builds, both at update 32 and
after emptying the list. Some earlier observations differed.

## When to opt in

Without anchor refill, a two-inbox prepend went from 0.7595 to
0.5613 ms with reuse enabled. Changing selection went from 0.8154 to
0.5591 ms. On the new build a fresh initial pair cost 3.9790 ms against
6.1438 with reuse. Fresh rows also won for wholesale replacement,
editing every preview and rerouting every click. Keep reuse opt-in.

### Commonplace Library

The [third example](../crates/moonframe-docs/examples/third.rs) runs
the real Library, shell, style and required components offline. A
synthetic provider supplies 200 notes. An experimental [Luau wrapper](../crates/moonframe-docs/examples/third/reuse.luau)
reuses frozen output for the first 64 rows by unique path, title,
preview and selection. The shipped app is unchanged. Each sample times
one synchronous dispatch or message through redraw. An independent
unmodified Library receives the same input outside that timer. We compare
the typed view, including source locations, all visible titles, excerpts,
paths and click actions, and the emitted note and context requests.
There are no note replies, file reads by a provider or editor completion.

| Median ms | Fresh on new core | Reuse with clone | Reuse with transfer |
| --- | ---: | ---: | ---: |
| First page | 0.9369 | 1.2254 | 1.2391 |
| Alternate clicks on first and last row | 0.6648 | 0.2568 | 0.2442 |
| Edit every fourth preview | 0.8880 | 0.6323 | 0.6467 |
| Rotate the visible rows by one | 0.8908 | 0.4434 | 0.4252 |

Six first pages and 60 warm samples per update scenario in each cell.
Reuse cut the median selection cost by 63% on the new core, at a 32%
first-page premium. Most of the gain already existed with cloning.
Transfer alone increased the edit median and selection p95 (0.315 to
0.383 ms). The wrapper measures combined Luau and core work. It does
not count Rust hits or establish a safe policy for arbitrary providers.

## Next decision

Keep the transfer in the shared reader. Before adding another cache,
instrument native construction per owner in both hosts. Compare an
unchanged sibling, a changed sibling and an explicit redraw with no
Luau work. Verify scroll, focus, style, bounds and click routing after
each draw. In Rune, let animations settle and observe actual wake
requests before attributing the clean-step paint to idle work.
The [frame measurements](frame-work.md) show where to look, but provide
no evidence yet for changing either backend upstream.
