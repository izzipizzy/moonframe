# Semantic projection for one draw

[Workspace::semantic_projection](../crates/moonframe-core/src/view_access/projection.rs#L12)
accepts the host's action scope, one owner and its current catalog revision.
It checks reachability and freshness before discovery. Either read or operate
can request it. The existing catalog supplies identity, order, selection,
support, disabled and duplicate flags. Truncated discovery returns an error.
A nonempty catalog gets one additional bounded walk of that owner to join
roles and public ancestry. Nothing is registered or updated on a redraw.

Version 1 returns owner, revision, permission, coverage and actions alongside
the numeric version. Coverage is `built`. A buffered list can include rows
outside the viewport and omit rows in the underlying collection. Physical
visibility, collection totals and private row positions are outside this
grant. Each action adds three fields to the existing public action data.

- `role` uses the core control role, including `button` for a clickable row.
- `parent` is the nearest public ancestor's zero-based index in this reply,
  or null. Private wrappers contribute no indices or depth. An index expires
  with the reply. Invocation still takes the action name, ID and revision.
- `available` requires a supported, enabled, unambiguous target. The client
  also needs operate permission. Dispatch rechecks the current draw and grant.

The projection adds no labels, messages, inputs, source, effect declarations,
private paths or mounted owners. Apps that use paths as public IDs already
expose those IDs through the catalog. Hosts still control which owners a
client can request. Core reads the existing tree, without asking Luau to
build additional rows.

## Evidence

Five [real Luau tests](../crates/moonframe-core/src/view_access/projection.rs#L137)
passed. They check exact output with a mounted child, namespace denial,
wrong-owner and stale revisions, duplicate occurrences against dispatch
checks, a changing typed guard, empty results, reorder, truncation and
list refill without a full draw.

[Raw paired timings](../scripts/explorer/raw/live/seven-1-projection.txt)
come from an unoptimized test build on a shared machine. The fixture has
10,000 logical rows. Each size used a fixed draw starting at zero-based
offset 200, ten warmup pairs and 100 measured pairs in alternating order.
Columns after the sample tag are built rows, iteration, catalog nanoseconds
and projection nanoseconds. Both paths include construction of the returned
Data. Timing excludes dropping that result, JSON, transport, layout and
presentation. No allocation counts were collected.

| Built rows | Catalog median / p95 / p99 (ms) | Projection median / p95 / p99 (ms) | Median paired increase (ms) |
| ---: | ---: | ---: | ---: |
| 16 | 0.1374 / 0.1908 / 0.2460 | 0.1814 / 0.2797 / 0.3245 | 0.0330 |
| 128 | 0.8665 / 1.5400 / 1.7342 | 1.1474 / 2.2028 / 3.1240 | 0.2444 |
| 512 | 3.4276 / 4.0159 / 4.9019 | 4.3535 / 5.1096 / 5.5599 | 0.9367 |

Medians average the middle pair. Tail percentiles use nearest rank.
The 512-row median alone consumes over half of 8.33 ms in this build.
Keep requests explicit. If a host needs repeated large reads, measure an
optimized build and consider sharing the catalog's existing walk before
introducing a cache.

Run the focused tests from the repository root. For the measurements use
the second command with the same environment.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe-core --lib view_access::projection::tests
cargo test --locked -p moonframe-core --lib view_access::projection::tests::projection_costs -- --exact --ignored --nocapture
```
