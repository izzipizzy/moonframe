# Cabinet Atlas · first native replay

From the repository root:

```sh
just atlasbench
python3 -B -m unittest discover -s scripts/atlasbench
just finderbench  # separate, creates up to 100k files temporarily
```

`just atlasbench` first runs the identity, clipping and camera tests, then two release timings. The geometry model is **test-only** until a viewport host can consume it. No desktop, model, photo collection or GPU is required. This is not a display benchmark.

## What runs

- [The same collection](../../design/cabinet/atlas/collection.js) drives the offline design study and native replay. The test parses its JSON literal (no JS execution), scans temporary empty files and substitutes the board's illustrative byte counts. It assembles one in-memory collection across those test folders only. Production permissions and directory traversal are unchanged.
- [Trace v1](trace.json) has logical viewport dimensions and cell pitch, a column count for stress tests and ordered events. `select` reveals a named fixture at the center. `zoom` gives a multiplier and local pointer x/y; `pan` is a camera delta in logical points; `resize` preserves world center. `lens` regroups by date, subject, descending size or original order, matching a normalized point inside a print. `detail` and `back` check a round-trip checkpoint. No sleeps, inferred subjects or rendered transitions. The test requires a complete permutation, the same visible hit, and <10⁻⁷ point computed drift. Those checks are not a measurement of actual input drift.
- A separate exhaustive intersection oracle covers empty edges, negative origins, far offsets, fractional camera scales, clamps and the partial last row. The stress benchmark zooms and visits only intersected cells across 4,096 poses for each implicit grid (20k, 100k, 1M). The million-entry case **does not allocate a million records**. Report peak visits and timing percentiles; these tiny loops approach clock resolution. They do not measure native scene construction or texture work.
- `demand` exercises the real `Viewport::request` on 512 temporary JPEG-named paths. It varies the first index across 64 offsets in 5-entry increments, discards one warm pass and measures 32 passes. The engine is not configured, so this stops after collecting the paths. No bytes are decoded. `rows` controls for the ordinary List path by materializing those same `Data` rows and their human-readable labels. Each percentile is over 2,048 samples, in nanoseconds.

## Release comparison

Apple M4 Max, `3f6d2a38` vs the first Atlas projection change. The same `listing/bench.rs` was added to the baseline under `#[cfg(test)] mod bench;` in `listing.rs`. Both release binaries were built first, then run consecutively in A/B/B/A order with `atlasbench_demand --ignored --nocapture --test-threads=1`. Values below are each run's p50 / p95 **µs per viewport**, not pooled percentiles. No outlier removal.

| Run | Demand 24 | Demand 192 | List control 24 | List control 192 |
| --- | ---: | ---: | ---: | ---: |
| A | 22.000 / 24.916 | 175.542 / 187.083 | 20.334 / 22.917 | 159.291 / 168.917 |
| B | 1.042 / 1.458 | 7.459 / 7.917 | 20.250 / 20.959 | 159.667 / 176.125 |
| B | 1.000 / 1.292 | 7.292 / 7.584 | 19.625 / 21.708 | 156.459 / 166.083 |
| A | 22.166 / 24.416 | 173.791 / 187.000 | 19.917 / 22.166 | 159.666 / 165.375 |

The optimization skips formatted display rows for native thumbnail demand. It does not accelerate general row construction. A separate `just finderbench` run on each build saw 10k Luau selection/view p50 2.986 → 3.030 ms and 100k 3.397 → 2.707 ms. These unbalanced samples are not evidence of a selection improvement. The historical click-to-highlight results remain separate.

## Preparing a real corpus (opt-in)

```sh
python3 -B scripts/atlasbench/corpus.py /path/to/local-jpegs > /tmp/cabinet-corpus.json
```

Use an explicitly prepared, flat, owned, fully local directory. This reads **all** JPEG bytes and warms the OS cache. Do not run on cloud placeholders, live private libraries or untrusted trees. Run separately from timed tests. Default: exactly 20,000 non-hidden `.jpg` / `.jpeg` paths; pass `--count N` only for smaller smoke tests. Reject links, duplicate encoded content, obvious invalid headers and changed files. The manifest contains counts, bytes and SHA-256 of the ordered binary SHA-256 digests, never filenames or per-image digests. Compare it on both machines before comparing runs. It cannot certify image quality, distinct scenes or decodability; keep failed decodes in coverage denominators. No real 20k corpus is bundled or claimed as measured.

## Native contract

`directories[path].snapshot` names one immutable backing entry vector within the current provider lifetime. `slots[i]` gives the one-based source slot corresponding to `entries[i]` through the same filtered permutation. Pair them for within-snapshot identity; neither a slot alone nor an inode alone is a key. Sort/filter change `revision`, not `snapshot`. A different backing vector, including a provisional → complete replacement, starts a new snapshot. Do not persist these keys or authorize file operations with them. Native thumbnail requests must still match the active published revision, use visible indices only, and pass the normal file policy. A durable rename broker, historical identity, GPU residency and the native spatial surface are later work.
