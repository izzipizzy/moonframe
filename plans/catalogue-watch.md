# How much of a full reload still runs on the window thread?

16 December 2026 · [Raw pairs and patches](../scripts/explorer/raw/catalogue-watch/) ·
[Benchmark](../crates/moonframe-core/src/workspace/load/tests.rs#L266)

A full watcher reload used to build every component preview while the
window waited. Evaluating them in [parallel](catalogue-cost.md) still left
the window waiting for the slowest batch. Moving that work to a background
task reduced the time spent applying the reload in every pair. Total
elapsed time increased. Measure both when deciding what to ship.

## What changed

GPUI prepares the catalogue on its background executor after a full burst
settles, excluding package changes. Rune starts one worker for a full
burst and coalesces further edits until it delivers the result. The
threshold is 48 loaded components when watching starts. Small apps,
manual reloads and isolated shell edits keep their existing paths.

```mermaid
sequenceDiagram
    participant UI as Window
    participant W as Watcher and worker
    participant FS as App files
    UI->>W: Register roots and compiled chunks keyed by exact source
    FS-->>W: Full reload requested
    W->>FS: Read components, style and translations
    par Prepare
        W->>W: Evaluate previews in isolated Luau states
    and Keep interacting
        UI->>UI: Accept further user input
    end
    W-->>UI: Deliver one set of previews with its inputs
    UI->>FS: Read current files
    alt Same workspace, sources, rules and translations
        UI->>UI: Install previews
    else Changed or invalid
        UI->>UI: Rebuild from current inputs
    end
    UI->>UI: Reload modules with state at delivery
```

The seed shares immutable compiler output and source allocations. Each
worker builds its own VM state. A changed source misses the cache. The
snapshot checks paths, source bytes or read errors, the resolved stylesheet,
locale and ordered translation resources. A stale snapshot cannot displace
new text or a newer user action. The tests cover those cases, a foreign
workspace, a broken stylesheet, watcher bursts and a second edit before
the Rune frame. The remaining synchronous file reads and module loading
still matter.

## Results

Each line is a separate process. Within one warm workspace, 16 pairs
alternate the order of inline and worker reloads. All 248 component
entries must equal the original after each reload. Times in ms, medians.
The last two columns use worker minus inline **within each pair**.

| Run | Inline apply | Worker apply | Worker total | Δ apply | Δ total |
| --- | ---: | ---: | ---: | ---: | ---: |
| pilot, debug | 161.394 | 30.251 | 194.129 | −134.196 | +50.131 |
| warm, debug | 202.839 | 35.977 | 236.167 | −167.366 | +43.311 |
| release, busy | 111.446 | 23.724 | 124.446 | −85.510 | +18.906 |
| plain1 | 34.596 | 9.060 | 46.277 | −25.925 | +11.326 |
| seeded1 | 33.217 | 8.139 | 40.430 | −25.179 | +6.963 |
| seeded2 | 33.458 | 7.966 | 40.119 | −25.318 | +6.982 |
| plain2 | 34.658 | 8.786 | 46.690 | −25.745 | +12.318 |

The first runs overlapped other builds or guest work. The final four
release runs went back to back in the order shown. Seeding from the
existing compiler cache brought preparation from 37.31 and 37.79 ms to
32.30 and 32.20 ms. The extra elapsed time narrowed to about 7 ms.
Cache capture at watcher registration is outside this measurement.
The seed retains references to the initial entries for the watcher's
lifetime. Measure registration cost and retained memory separately.

Only 22 of the 32 seeded repeat applies fit in 8.33 ms. Their nearest-rank
p95s were 9.45 and 9.33 ms, before any layout or rendering. Keep working
on the second read and module reload before claiming next-frame response.

## Reproduce

Host arm64 macOS 27.0.1, Rust 1.100.1. Use a scratch copy of the full
repository at `3315d225`. From the raw folder in this archive, apply
`watch.patch` with `patch -p1` at the scratch root for the seeded build.
Create `crates/moonframe-core/src/component` first. Check `source.sha256`
against that snapshot. For the plain build also apply `plain.patch`.
The first scratch build lacked the conformance directory needed by the
test binary. Restoring that directory fixed compilation. Both overlays
were reconstructed and compared with the measured source.

```sh
cargo test --locked --offline --release -p moonframe-core --lib -- \
  --ignored --nocapture --test-threads=1 measure_prepared_catalogue
```

The debug pilots omitted `--release` and set `CARGO_PROFILE_DEV_DEBUG=0`
and `CARGO_INCREMENTAL=0`. In `builds.sha256`, core-test ran pilot,
core-warm ran warm, core-release ran release and seeded1/2, and core-plain
ran plain1/2. Keep each process separate. Save fields after
`catalogue-watch,` as pair, worker, components, prepare, apply, total.
The last three fields are nanoseconds. Preparation includes worker launch
and join in the benchmark. Only the harness waits for the result. Inline
preparation is two clock reads. Apply includes the current file reads and
full workspace reload. No save, debounce, drawing or display is timed.
All inputs stay unchanged to isolate the reusable path. The
[guest launch study](launch-memory.md) used earlier binaries and measures
a different operation.
