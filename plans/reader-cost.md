# What a reused row still costs

14 December 2026. Follow-up to [shared view conversion](view-cost.md).
After that change about 96% of a winning two-inbox update still went
through view construction. We asked three questions. How many allocations
could disappear without changing Luau? What if Luau reused a row it had
already built? Would a user see a faster response on either host?

**Keep the reader change for everyone. Offer row reuse to lists with
frequent, small updates.** On this workload the reader saved about
0.20 ms per paired update. Reusing rows saved another 0.93 ms, but added
3.48 ms to the initial stage relative to the new reader. Four similar
updates would roughly repay that cost. A list that keeps replacing its
entire viewport may never repay it.

[Full distributions](reader-measurements.md) ·
[Raw runs](../scripts/explorer/raw/reader) ·
[Reproduction](../scripts/explorer/README.md#reader-allocations-and-row-reuse)

## One fewer allocation at a time

The baseline is c0ad46e7. We built three locked releases on an M4 Max,
macOS 27.0.1. Each process replayed one captured update with two separate
owners. We alternated the three binaries at every sample, in batches
using full, isolated, isolated and full component catalogues. Each batch
includes a warmup and 30 retained observations per build. All captures
matched after accounting for the intentionally different component and
owner source hashes. Each winning update still drew each owner once and
read 65 and 66 provider rows. A missing read or changed observation
fails the experiment.

The [reader](../crates/moonframe-core/src/read.rs) now keeps an index
inline and folds it into the next element's diagnostic path. Saved paths
still reconstruct the original field names, indices and depth. During a
[table scan](../crates/moonframe-core/src/read/fields.rs), an ordered
sequence of up to 32 children can keep the values it already visited
and borrow a shared slice of positions. For sparse, false, unordered
or larger sequences it can discard up to 32 speculative values and
read the positions in order. A caller requesting only values no longer
builds a second vector of positions.

We built three more binaries with a [counting allocator](../scripts/explorer/controls/allocations.rs)
in temporary source copies. Each number below is the median of six full
catalogue observations after excluding warmups. We sum the two owners
within each run before taking the median.

| Successful Rust requests | Baseline | Reader | Reader + reuse |
| --- | ---: | ---: | ---: |
| Allocations across both installs | 33,837.5 | 30,382.5 | 30,588 |
| Within row conversion | 31,747 | 28,292 | 28,293 |
| Reallocations across both installs | 896 | 896 | 896 |
| Requested bytes across both installs | 4,149,929 | 4,059,857 | 3,994,637 |

Counting covers the calling thread inside each `set_host_input` and a
nested interval around `tree.child` after the Luau callback returns.
The small anchor refill is outside installation. We count successful
alloc and alloc_zeroed calls and separately count realloc with its entire
new size. Bytes include all three. The [GlobalAlloc contract](https://doc.rust-lang.org/std/alloc/trait.GlobalAlloc.html)
allows the compiler to elide allocations. These numbers describe those
binaries, exclude allocations bypassing Rust's global allocator and say
nothing about live heap size, VM retention or RSS. We excluded every
instrumented timing from the comparisons below.

The reader removed 10.2% of allocation calls and 2.2% of requested bytes.
Row reuse saved time even though the number of conversion allocations
barely moved. A row hit still crosses the Luau boundary and builds
validated Rust nodes.

## What can safely survive a prepend?

For a bounded [conversation list](../app/components/conversation-list.luau),
pass `reuse_rows = true` with `list_id`. The default and inline paths
keep constructing fresh rows. A hit needs an ID and the same scalar
fields, effective selection and click destination. We read those fields
once per call, compare in both directions to catch removed optional
fields, and retain no source proxy. The first returned tree and nested
messages and styles are frozen. The opt-in assumes pure avatar and
count-bubble components returning fresh, acyclic tables. Custom children
that retain state or share mutable tables should leave it off.

Two generations of 64 calls bound retention to 128 entries per component
VM. This bounds entry count only. Lists sharing the component can evict
one another. In a real Luau test, 62 identities survived a two-item
prepend. [Workspace tests](../crates/moonframe-core/src/tests/messaging.rs)
compare the resulting nodes with fresh construction, including a
replacement using the same length and revision, selection changes,
scrolling and offscreen edits. Future row fields must join the snapshot.

Times below are median / nearest-rank p95 in ms. Each cell uses 60 samples.

| Operation | Baseline | Reader | Reader + reuse |
| --- | ---: | ---: | ---: |
| Full initial stage | 17.175 / 17.946 | 16.662 / 17.390 | 20.137 / 21.066 |
| Full paired update | 4.372 / 4.612 | 4.172 / 4.460 | 3.244 / 3.579 |
| Full two views | 4.167 / 4.354 | 3.950 / 4.212 | 2.980 / 3.248 |
| Isolated paired update | 4.558 / 4.860 | 4.295 / 4.590 | 3.381 / 3.671 |
| Explorer selection | 1.017 / 1.331 | 0.989 / 1.286 | n/a |

The initial stage includes feed startup, initial rows and ownership
checks after the workspace opens. It does not isolate freezing. At the
same batch and sample position the reader won 99 of 120 update pairs.
Reuse beat the reader in all 120. Across full updates the two views still
took 91.99% of total apply time with reuse, down from 95.10% here.
Explorer exercised a different component in four batches alternating
selection between rows 1 and 64. Only the shared reader applies there.

## What reached a screen?

The [physical display run](physical-display.md) measured independent
120 Hz clock targets. The following clicks instead ran in one isolated
60 Hz macOS guest, using the same 10,000 files for both visible windows.
We rebuilt both native hosts using the benchmark profile with only the
reader changed. We alternated host order across baseline, reader,
reader and baseline, with tracing off. Each batch had six open/close
cycles. The other window's sampled region remained blank on all 48
openings. Every capture is retained. The tables drop the first per batch.

| Posted click to changed capture, ms | Baseline | Reader |
| --- | ---: | ---: |
| GPUI batch medians | 72.894, 81.707 | 56.948, 67.054 |
| GPUI pooled median / p95 | 73.084 / 120.089 | 64.494 / 118.418 |
| Rune batch medians | 51.688, 46.823 | 42.733, 56.424 |
| Rune pooled median / p95 | 49.422 / 64.418 | 50.031 / 67.490 |

Ten warm observations per cell make p95 the maximum. GPUI improved
in both comparisons. Rune changed direction. The VM and capture
schedule can move a result by a refresh interval or more. The link
observer was running for part or all of each batch. We cannot attribute
the GPUI difference to conversion alone or claim a physical latency win.
Finder was not rerun. The [original comparison](interaction-postmortem.md)
used different conditions.

Each batch also has a separate compressed display clock. Only Rune
before-b and after-a passed all clock checks. Three recordings lost
video slots and three ended before the last click. These failures rule
out comparing target counts across builds. We kept all eight click
batches independent of clock coverage. Four additional three-click
reader runs tested the join only. Rune clock and GPUI check1 and check2
passed, while GPUI clock lost slots. The last GPUI check spanned eight
observed targets on one opening. This does not identify a dropped frame.

## Next experiment

Start with the 28,292 remaining conversion allocations. Compare the
same frozen row with fresh conversion under changing theme, owner,
source line, event routing and list position. A reusable checked subtree
must preserve each of those semantics and the runtime budgets. Measure
repeated prepends, complete replacements, retained bytes and first draw
before extending this beyond the component. These results give no new
reason to change GPUI or Rune upstream.

[The follow-up](checked-rows.md) measures that reuse, the cost of a
changing window and the memory left after clearing a large inbox.
