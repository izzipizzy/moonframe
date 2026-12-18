# The cost of checking preview inputs again

16 December 2026 · [Recorder](../scripts/explorer/catalogue-recheck/record.py) ·
[Busy run](../scripts/explorer/raw/catalogue-recheck/loaded/timings.csv) ·
[Repeat](../scripts/explorer/raw/catalogue-recheck/repeat/timings.csv) ·
[Builds](../scripts/explorer/raw/catalogue-recheck/repeat/builds.sha256)

[Background catalogue preparation](catalogue-watch.md) lets the window
keep accepting input while the worker prepares previews. A component
can change a second time before the window takes the result. The original
watcher reads the files again to guard against that case. What does it
cost to keep this guarantee?

## The directory scan

The [layered file lookup](../crates/moonframe-core/src/roots.rs#L450)
used to call `is_file` on every path, even names with the wrong extension.
The candidate filters by name first and asks the directory entry for its
type. When the directory already supplied a regular file type, the scan
can skip a separate metadata query. Symlinks and unavailable types still
use a path check. The highest applicable layer wins. A directory called
`card.luau` and a dangling link cannot displace a lower file.

This changes discovery only. Every selected source is still read.
The workspace compares the actual contents with the worker snapshot
before reusing the previews. The regression test replaces a component
with different text of equal length and restores its modification time
before delivery. It requires a rebuild and the newer title.

## Reproduction

Use a scratch copy of `3315d225` on arm64 macOS. The original experiment
used Rust 1.100.1. Create `crates/moonframe-core/src/component` and
`crates/moonframe-core/src/workspace/load/tests`. Apply the previous
[watcher overlay](../scripts/explorer/raw/catalogue-watch/watch.patch)
and then [the benchmark](../scripts/explorer/raw/catalogue-recheck/instrument.patch),
both with `patch -p1` at the scratch root. Build the control and copy the
reported test executable outside the build directory. Apply the
[scan change](../scripts/explorer/raw/catalogue-recheck/scan.patch), check
[source hashes](../scripts/explorer/raw/catalogue-recheck/source.sha256)
and repeat for the candidate. The saved overlays reproduce the measured
sources before the additional same-size edit test.

```sh
cargo test --locked --offline --release -p moonframe-core --lib --no-run
# After both builds, from the measurement kit, using fresh output paths
python3 -B scripts/explorer/catalogue-recheck/record.py OUTPUT CONTROL SCAN
```

Four blocks alternate which executable starts first. Each new process
opens the same 248-component bundled toolbox with a minimal shell and
hidden demos, then runs 16 full reloads. Every catalogue must match
the original and the workspace must report no problems. The runs
within a process share filesystem and bytecode caches.

All durations are in nanoseconds. Registration measures creating the
loader with its seed. The harness repeats that operation to measure it.
A real watcher registers once. Preparation includes thread launch and
join in the harness. Apply starts when the owner receives the result.
The sources interval covers discovery, reading, feature filtering and
installing the library. The catalogue interval includes equality checks
and merging component rules. Total includes preparation and apply.
No watcher debounce, drawing or display time is included.

## Decision

Keep the original lookup in production. The proposed scan reduced the
pooled median of the source stage in both campaigns. The effect changed
direction between blocks and did not translate to a faster median apply.
Each row below covers 64 full reloads. Durations are in milliseconds,
with the nearest-rank p95 in a separate column.

| Campaign and build | Register | Sources | Apply | Apply p95 | Total |
| --- | ---: | ---: | ---: | ---: | ---: |
| Builds active, control | 3.033 | 11.798 | 20.877 | 43.902 | 134.349 |
| Builds active, scan | 3.034 | 10.314 | 21.007 | 35.547 | 140.697 |
| Repeat, control | 2.971 | 8.254 | 14.725 | 17.430 | 82.237 |
| Repeat, scan | 2.972 | 7.972 | 14.755 | 20.318 | 84.920 |

The [first hashes](../scripts/explorer/raw/catalogue-recheck/loaded/builds.sha256)
match the repeat. The first run overlapped large builds on this Mac.
We repeated after those builds eased. Neither campaign controlled the
rest of the machine. In repeat block order the control source medians
were 5.645, 9.013, 8.446 and 7.961 ms. The candidate recorded 8.447,
9.906, 7.838 and 7.752 ms. Treat the four processes as the independent
units when reading the pooled values. All 256 apply intervals exceeded
8.33 ms. The previous watcher study ran separately under different load.

Next, move the remaining file reads to a worker. Keep exact source
verification and exercise a second edit between verification and handoff.
The [overlay tests](../crates/moonframe-core/src/roots.rs#L470) and the
same-size replacement case protect correctness while that changes. The
archived patch retains the measured version of the tests, before local
lint cleanup.
