# When a checked row can cross a redraw

14 December 2026. The [previous experiment](reader-cost.md) still
allocated about 28,292 times inside conversion of two visible inboxes.
We tried carrying the successful validation of an immutable Luau row
across a redraw. Then we forced the worst case by replacing both windows
on every update.

**Use `reuse_rows = true` for a bounded conversation list whose rows
usually survive the next update. Leave it off for a mostly static list
or a stream of complete replacements.** The framework recognizes frozen
row trees regardless of which component made them. The choice to
construct those trees stays with the author.

[Distributions](checked-measurements.md) · [Samples and hashes](../scripts/explorer/raw/checked) · [Reproduction](../scripts/explorer/README.md#checked-rows)

## Paired replay

Baseline 3264c67c and the new release ran back to back on the same
M4 Max running macOS 27.0.1. Both enabled conversation row reuse. Each
fresh process applied the same recorded pair of provider updates, with
one and two items prepended, then restored the scroll anchors. Both
owners still read 65 and 66 rows respectively. The reader uses the
new closure for subsequent scrolls. We checked all observations,
including selection, logical focus, ownership and queued effects. Only
the digest of the changed conversation component differs in the captures.

Median / nearest-rank p95 in ms, 60 samples per cell. The replay alternates
binary order per sample, with four batches in full, isolated, isolated,
full catalogue order. Sample zero of each batch is excluded.

| Operation | Previous | Current |
| --- | ---: | ---: |
| Full catalogue, two updates with anchors | 3.332 / 3.626 | 1.265 / 1.528 |
| Full, just the two views | 3.051 / 3.300 | 1.016 / 1.227 |
| Full initial stage including setup and checks | 20.627 / 21.537 | 17.660 / 18.675 |
| Isolated catalogue, two updates with anchors | 3.398 / 3.806 | 1.242 / 1.501 |
| Explorer selection, ordinary mutable rows | 0.983 / 1.163 | 0.961 / 1.199 |

The median full update fell 62.0%. The new version won 59 of 60 matched
full updates and 60 of 60 isolated ones. We kept the 4.204 ms full update
and the 58.727 ms initial stage. Median view share within each full pair
fell from 91.64% to 80.42%. Explorer p95 rose slightly. We have no evidence
of a material Explorer speedup. These are workspace timings, excluding
native layout, drawing and display. There was no new Finder or physical
screen test and no change to either renderer.

We built a separate pair of releases with the [thread-local counting
allocator](../scripts/explorer/controls/allocations.rs). Medians across
six full samples show **28,292 to 6,678 allocations** during row
conversion (76.4% fewer), 640 to 15 reallocations and 3,563,680 to
1,982,080 requested bytes. The nested interval starts after the callback
and covers the lookup, eligibility check on misses and conversion or clone.
Across both entire installs the allocation count went from 30,587.5 to
8,639. Requested bytes include the new size of reallocations. These
counters omit allocations outside Rust's global allocator. The timings
above exclude the instrumented binaries.

## What the runtime trusts

1. Call the current row function every time a full read reaches the row.
   This observes the current data, reads and actions even for providers
   that replace a whole snapshot without changing its revision.
2. [Luau freezes shallowly](https://rfcs.luau.org/function-table-freeze.html).
   Before admitting a miss, [check every descendant](../crates/moonframe-core/src/node/read/immutable.rs).
   Only frozen, metatable-free tables with scalar leaves qualify. Reject
   aliases, cycles, functions, userdata, buffers, exotic keys and anything
   beyond 16 levels, 64 tables or 512 entries. A rejection uses normal
   conversion. Only successful rows without problems earn a reusable
   identity. A function-backed nested list cannot qualify.
3. The [module](../crates/moonframe-core/src/module.rs) retains at most
   128 identities per view across its lists. Each stamp holds a strong
   table handle, preventing pointer recycling. The checked node already
   belongs to the previous view. A [hit](../crates/moonframe-core/src/node/read/reuse.rs)
   needs the same table, list, owner, stylesheet generation and depth.
   It clones that node even if the row has moved. No second cache of Rust
   trees is needed. Charge the original node count. On overflow read
   normally to get the diagnostic at the right child.
4. Strict draws bypass reuse. Evict stamps as rows leave the viewport.
   Failed draws, reloads and style changes cannot transfer an old proof
   to a different view. A changing diagnostic keeps its new location.
   The host must never thaw a retained table. Entry limits bound counts,
   not the storage of sparse tables or long strings.

The ordinary `type` and `table.freeze` paths now run inside Luau.
A private wrapper still consults Rust for userdata, preserving the
read-only table behavior of data proxies. No raw helper is exported.
The comparison measures the combined changes. It cannot isolate each
helper's contribution.

## Why the second design keeps fewer rows

The first implementation still sealed the entire window when every
conversation changed. In the [early run](../scripts/explorer/raw/checked/early)
a paired replacement cost a median 6.567 ms with reuse enabled and
3.912 ms fresh. Other builds heavily contended for CPU during that run,
particularly during the later paired replay. We kept its raw samples
separate. Machine activity outside these experiments was uncontrolled.

The [conversation component](../app/components/conversation-list.luau)
now stops sealing new trees after 128 consecutive misses. It remembers
private scalar snapshots only. The first repeat builds and seals a
fresh tree. This prevents a caller from mutating a previously exposed
row and having that mutation appear in the cache. The miss counter and
two 64-call generations are shared within the component VM. Multiple
lists may compete. A list becoming empty clears its own entries. A row
whose input strings including list ID total more than 4 KiB skips this
cache. This is a policy for the demo component, separate from the
runtime's structural checks.

The [new workload](../crates/moonframe-docs/examples/churn.rs) times two
installs after opening a workspace, without anchor refill. It checks
all 128 visible rows against independent fresh construction outside
the timed interval. Each source row is read exactly once, with no
offscreen reads. The list revision stays fixed while the delivery
generation advances. Output fingerprints must agree across modes and
releases. Median ms, 60 warm samples per scenario and 12 initial pairs.

| Scenario | Old reuse | New reuse | New fresh |
| --- | ---: | ---: | ---: |
| First installs | 6.587 | 6.124 | 3.853 |
| Prepend one and two rows | 3.118 | 0.822 | 3.900 |
| Select first or last visible row | 3.076 | 0.798 | 3.836 |
| Edit every fourth preview | 3.905 | 2.131 | 3.874 |
| Replace every ID | 6.668 | 4.190 | 3.850 |
| Change all previews, same IDs | 6.751 | 4.268 | 3.868 |
| Change action, destination and event | 6.583 | 4.205 | 3.975 |

Full replacement improved 37.2% over previous reuse but remained 8.8%
slower than fresh construction on this build. Ordinary fresh updates
varied from roughly flat to 2.6% slower by scenario. Initial construction
still costs more when opting in. Neither the mean nor median of all six
workloads would describe a particular app's update pattern.

## How much survives emptying the inbox?

The [retention experiment](../crates/moonframe-core/src/tests/row_memory.rs)
creates a fresh workspace for each mode, preview length and shift, then
publishes the initial window, 32 updates and an empty source. It checks
each visible preview and uses a weak Rust reference to confirm each
previous provider source was released. We sampled Luau VM bytes before
and after two collections after every publication, in separate processes
from the timing benchmarks. These are allocator observations, including
page slack. They exclude native rows, backing data and other VMs. They
are neither process RSS nor peaks.

| Reuse enabled, bytes after GC | Old update 32 | Old empty | New update 32 | New empty |
| --- | ---: | ---: | ---: | ---: |
| 80-byte previews, replace | 2,172,588 | 2,172,588 | 1,244,892 | 966,772 |
| 80-byte previews, prepend two | 1,256,428 | 1,256,428 | 1,290,772 | 963,572 |
| 16 KiB previews, replace | 4,264,772 | 4,264,772 | 953,780 | 953,780 |
| 16 KiB previews, prepend two | 2,343,646 | 2,343,646 | 953,780 | 953,780 |

The empty starting VM itself rose from 919,756 to 952,500 bytes.
Ordinary prepends also retained slightly more while visible. The
largest improvement came from skipping oversized rows and releasing
entries on empty. The remaining conversion cost includes cloning
owned nodes. Next, measure that clone separately and test an ownership
transfer that preserves the previous view if a later row fails.

[The transfer experiment](row-transfer.md) implements that rollback
test and compares whole installations with and without the clone.
