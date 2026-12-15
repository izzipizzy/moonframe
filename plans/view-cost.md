# Making the shared Luau view build cheaper

14 December 2026, Apple M4 Max, macOS 27.0.1, Rust 1.100.1. Follow-up to
[where a winning update waits](host-latency.md). The two-inbox replay put
about 96% of a paired update inside two full view builds. That fact alone
could justify very different work on the VM, the reader or invalidation.

**Decision.** Keep running the user's code on fresh inputs. Make ordinary
Luau element construction and validation cheaper in the shared runtime.
Both hosts get the change. There is no new API for authors, renderer fork,
dependency, global cache or persistent timing hook.

## Release comparison

The control uses core at 590f0222. Both copies use the same examples,
components, worker protocol and locked dependencies. The extra per-row
timers are absent in both. Entries are median / nearest-rank p95 in ms.
Each cell has 60 observations after dropping sample zero in each batch.

| Operation | Before | After | Median reduction |
| --- | ---: | ---: | ---: |
| Full catalogue, paired apply | 6.478 / 6.955 | 4.190 / 4.586 | 35.3% |
| Full, two view builds | 6.232 / 6.683 | 4.007 / 4.346 | 35.7% |
| Isolated catalogue, paired apply | 6.484 / 6.930 | 4.241 / 4.674 | 34.6% |
| Isolated, two view builds | 6.268 / 6.692 | 4.090 / 4.484 | 34.7% |
| Explorer selection dispatch | 1.313 / 1.386 | 0.888 / 0.905 | 32.4% |
| Explorer view build | 1.166 / 1.189 | 0.753 / 0.764 | 35.4% |

In the [inbox controls](../scripts/explorer/raw/view-cost/inbox.csv) all
120 retained pairs improved. Matching observations by batch, mode and
sample gives a median saving of 2.280 ms full and 2.238 ms isolated.
This differs slightly from subtracting medians. View builds still use
95.82% of full apply time, down from 96.18%. Row refills also became
cheaper, from 0.166 to 0.107 ms. The useful outcome is time saved.

The [Explorer control](../scripts/explorer/raw/view-cost/explorer.csv)
uses a native directory provider and a warm workspace. It primes a
128-file listing, renames the first file, publishes a new source with the
same length and revision, scrolls away and back, and requires the stale
click to fail. It alternates selections at rows 1 and 64. Each dispatch
must produce one update and one full draw. After each click the benchmark
checks all 64 identities, the highlight and the selection in Luau state.
Setup, resolving the click and verifying the result are outside dispatch.

## Opening the view timer

The [optional probe](../scripts/explorer/controls/view-cost.patch) follows
the real call stack. Module::run_view returns a list and its row closure.
The Rust reader calls that closure as it walks the tree. Timing the reader
as a whole would charge the closure's Luau work to conversion.

* Root covers the outer view call, including opening the app data lens.
* Calls sum the outer list row calls including component construction,
  reads of native data, VM crossings and possible garbage collection.
* Children sum conversion of the returned row trees into checked nodes,
  including path construction. For nested lists this interval also includes
  inner rows. The inbox fixture has one flat list per owner.
* Read includes both of these row intervals and surrounding list work.
  View also includes rules, installation and replacing the previous tree.
  All clocks measure elapsed time. None measures CPU cycles or VM time alone.

[Four cumulative builds](../scripts/explorer/raw/view-cost/probe.csv)
keep the same probe. These full catalogue numbers give paired medians in
ms. Each column is computed separately across 60 observations.

| Build | Root | Row calls | Row conversion | Apply |
| --- | ---: | ---: | ---: | ---: |
| Before | 0.021 | 1.871 | 4.130 | 6.369 |
| Add field reader | 0.021 | 1.847 | 2.885 | 5.074 |
| Add node reader | 0.018 | 1.848 | 2.556 | 4.729 |
| Add Luau constructors | 0.016 | 1.322 | 2.537 | 4.149 |

Rust row conversion accounted for 64.75% of apply before and 61.02%
after. Row calls began at 29.41%. The root was only 0.33%. The
isolated catalogue followed the same pattern, with conversion going
from 4.190 to 2.637 ms and calls from 1.891 to 1.341 ms. Compare
neighboring rows as cumulative changes. Their order can affect the
marginal gains. Use the separate release controls for the overall effect.

## What changed

1. A key used to borrow its Luau bytes for every candidate in the schema.
   Borrow it once. Reject impossible optional lookups using a mask of first
   bytes and keep exact name comparison on collisions. Reuse the sorted
   order of proxy maps. Keep the last static field inline until its path
   needs a child, a saved context or an error. The nearest element is part
   of that path.
2. Decode valid tags without building an error path. After full key
   validation, plain layout and text nodes skip unrelated readers. Reserve
   short child vectors directly and cap speculative reservation on wide
   trees. Strict diagnostics allocate owned notes only for missing rules
   and preserve their order relative to broken children.
3. The trusted prelude receives Luau's native type and frozen-table checks
   privately. Ordinary tables avoid repeated trips through Rust wrappers.
   Frozen tables and read-only app proxies still clone before stamping.
   A mutable table keeps its identity. The inspector still gets its line.

A child closure can mutate its parent's nested layout table. One attempted
simplification reused the earlier scroll frame after building children.
The regression test changes a parent area to an invalid width inside a list
callback. We kept the existing post-child validation. A stable action ID
also says nothing about changes in captured styles or props. Treating that
ID as a reusable tree would silently keep stale content.

## Experiment log and limits

The [five exploratory runs](../scripts/explorer/raw/view-cost/early/) used
the old stages command, one whole binary at a time. First and probeBase use
the original reader. fieldsOnly changes field decoding, probePrelude changes
constructors, and all combines the prototypes before the scrolling cleanup.
The first baseline had a pooled p95 of 38.310 ms versus 7.672 ms in the
repeat. Compilation overlapped some batches. The candidate even appeared
slower in the middle of this run. Keep these observations separate.

For the comparison we paused our builds and rotated executable order after
each observation. Each inbox sample starts a fresh process and workspace.
Four batches use full, isolated, isolated, full. Both controls take turns
going first. The four probes rotate through all starting positions. Explorer
runs before, after, after, before in fresh processes with 31 clicks each.
Sample zero is in every CSV. No other outliers were removed. Other machine
activity remained uncontrolled. The 248 release and 496 probe replays
all passed the same recorded observations. Each owner built 64 rows
and 897 nodes under the probe. All six binaries reproduced the original
capture byte for byte, including the rejected stale revision, winners,
anchor offsets, peer isolation, focus and effect order.

[Reproduce the comparison](../scripts/explorer/README.md#shared-view-conversion)
and see the [complete distributions](interaction-measurements.md).
Headless dispatch and apply exclude paint and presentation. These numbers
cannot establish a 120 Hz display result or a comparison with Finder.

## Next experiment

Measure allocation and copy costs inside row conversion. Then try explicit
immutable row dependencies with the current reader as the correctness
control. Force invalidation on source replacement, style or selection
changes and changed captured state. Compare complete nodes, diagnostics,
effects and retained row behavior after scroll. Keep memory bounded by the
visible window. Separately repeat the physical input-to-visible experiment
on GPUI and Rune before changing either host's frame scheduling.
