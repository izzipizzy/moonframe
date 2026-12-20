# Shared catalogue startup

16 December 2026 · [Probe](../scripts/explorer/catalogue-cost/) · [Observations](../scripts/explorer/raw/catalogue-cost/) · [Earlier startup study](startup-phases.md)

**The full 248-component catalogue and workspace opened faster in all 48 matched release pairs.** Median paired workspace savings were 186.60 ms and 116.73 ms in two runs. The first explicit gallery open after reload cost an extra 8.41 ms and 4.92 ms at the paired median. Keep that tradeoff visible.

## What the serial catalogue does

Eight fresh release processes with extra clocks in the original serial path. Times in ms are median / nearest-rank p95. Each row is aggregated across the toolbox within a process. Medians need not sum.

| Work | First open | Same-process reload |
| --- | ---: | ---: |
| Fresh Luau VM, sandbox and prelude | 34.68 / 41.24 | 30.95 / 37.76 |
| Compilation during component load, including imports | 70.34 / 88.21 | 0.00 / 0.00 |
| Other load and module evaluation | 20.43 / 25.00 | 17.60 / 20.97 |
| Read metadata, styles, tab declarations and example data | 8.89 / 11.17 | 7.92 / 9.60 |
| Preview, including init, build and node validation | 56.43 / 70.71 | 56.03 / 66.04 |
| Remainder, including teardown, entry assembly, rule merge and instrumentation | 12.21 / 14.78 | 13.08 / 15.39 |
| **Catalogue through rule merge** | **202.98 / 251.11** | **125.58 / 149.76** |

Reading the fields alone is cheap. Getting those fields requires running each Luau module, including imports. Deferring previews would leave that cost and change when preview failures surface. Instead, evaluate independent entries concurrently and keep the full result ready before the first view.

## Implementation and limits

[Library::catalogue](../crates/moonframe-core/src/component/catalogue.rs#L30) splits ordered sources into contiguous batches. The caller processes one. Scoped workers use the same filtered source snapshot and stylesheet, rebuilding their own localization state. Each [entry](../crates/moonframe-core/src/component.rs#L268) still gets its own fresh VM, memory limit and instruction meter. Results are consumed in source order, including broken components, before style merging. Raw log messages from concurrent Luau calls may interleave. No public API, deferred work, persistent pool or idle task was added.

The cap is the smallest of eight, available parallelism and one worker per 24 entries. Below 48 entries or above the 512-entry cache limit the original serial path applies. These bounds limit overhead and simultaneous allocations. They are conservative choices, with only the 248-entry case timed. The caller still waits for the catalogue. A failed spawn or incomplete batch leaves missing entries to the caller. Concurrent VMs and compiler work use more peak resources. Peak memory was not measured.

An exploratory eight-block sweep with a shared job queue measured serial / 2 / 4 / 6 / 8 worker medians of 219.67 / 132.82 / 72.00 / 63.02 / 43.07 ms. Discarding worker caches made opening the gallery 108.93 ms slower at eight workers (median paired). The final scheduler passes [immutable compiler output](../crates/moonframe-core/src/vm.rs#L282) keyed by exact source to and from thread-local caches. Only the compiler module constructs those pairs. Lua states stay local. The ten exploratory pairs in `transfer.csv` tested an intermediate implementation (+1.97 ms gallery). That interim build is not part of the reproduction script or the final comparison.

## Matched release results

Each run has 24 consecutive pairs, alternating which binary runs first. Columns show median / p95 ms and median of within-pair changes in ms. No outliers removed.

| Run | Interval | Serial | Final | Paired change |
| --- | --- | ---: | ---: | ---: |
| 1 | Catalogue | 253.21 / 416.76 | 61.55 / 127.32 | −184.07 |
| 1 | Workspace open | 284.35 / 1166.54 | 91.59 / 187.53 | −186.60 |
| 1 | Catalogue on reload | 151.10 / 229.31 | 50.51 / 107.09 | −93.75 |
| 1 | Full reload | 163.52 / 245.46 | 59.62 / 123.56 | −94.64 |
| 1 | Show gallery | 264.44 / 469.55 | 270.44 / 543.70 | +8.41 |
| 2 | Catalogue | 161.27 / 321.09 | 43.29 / 124.38 | −118.59 |
| 2 | Workspace open | 181.61 / 392.06 | 64.00 / 190.54 | −116.73 |
| 2 | Catalogue on reload | 98.86 / 191.49 | 36.92 / 83.09 | −63.16 |
| 2 | Full reload | 104.61 / 202.12 | 43.02 / 97.54 | −63.30 |
| 2 | Show gallery | 174.31 / 520.09 | 179.77 / 398.37 | +4.92 |

Apple M4 Max, 16 logical CPUs, macOS 27.0.1 (26A434), rustc 1.100.1, workspace release settings. Busy shared host with concurrent builds. One-minute load average sampled before launches in run two ranged from 45.01 to 56.37. Gallery was faster in only 9/24 and 8/24 pairs. Host load varied substantially, so compare within pairs. These are core wall times on this host. They do not measure a renderer, a guest, first input, or cold storage.

Both arms use the same bundled toolbox directory (`app/components`, `app/style.luau`) and minimal startup shell with no retained mods, messaging enabled. Each fresh process opens a workspace with hidden demos, reloads it once, then calls `show_demos(true)`. The common catalogue timer starts after reading sources and stops after rule merging. Its output is included in workspace totals. Detailed per-entry clocks run only in `phases.csv`. Raw durations are nanoseconds. Empty fields indicate disabled instrumentation.

## Reproduce

From the workspace root with local Cargo dependencies available, run the script below with a new directory. It stages private copies, applies the serial control and experimental patches only there, and wraps each build and measurement in the 270-second rail timeout. The second command summarizes the saved observations independently.

```sh
bash scripts/explorer/catalogue-cost/run.sh target/catalogue-rerun
/Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name catalogue-report -- timeout 270 python3 -B scripts/explorer/catalogue-cost/report.py scripts/explorer/raw/catalogue-cost/*.csv
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name catalogue-tests -- timeout 270 cargo test --locked --offline -p moonframe-core --lib component::catalogue::tests
```

Three [unit tests](../crates/moonframe-core/src/component/catalogue.rs#L109) passed. They compare real toolbox entries against serial results and check cache retention, independent sandboxes, first-view localization and tab kinds, style precedence, gallery reload after an edit, and ordered syntax, import and preview errors.
