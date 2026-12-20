# Reading the same Luau view twice

On 16 December 2026 the production checked reader took **7.60% less time** on the dense conversation list. Across 32 fresh comparison processes, the median paired saving was 205 µs. All 32 process medians favored production even when we split the data by which reader ran first. All 1,680 measured pairs, including duplicate controls, agreed on the checked tree.

This isolates one core call. The earlier [GPUI and Rune windows](reader-hosts.md) ran separate application builds and gave mixed results. This experiment used a single optimized core executable on the host. It cannot establish a frame, input, worker or application speedup, or explain all of the variance between those windows.

## How much changed

A is the previous traversal with `Table::pairs`. B is production with `Table::for_each`. For each view compute 100 × (1 − B/A). Positive means production finished sooner. Take the median within each process, then the median across processes. The quartiles are medians of the lower and upper halves. The sample size for the main result is 32 processes.

| Warm comparison | Median | Middle half | Range | Positive processes |
|---|---:|---:|---:|---:|
| Both orders | 7.60% | 6.81 to 7.92% | 4.70 to 8.66% | 32/32 |
| AB, production second | 5.93% | 5.34 to 6.54% | 3.58 to 7.99% | 32/32 |
| BA, production first | 8.55% | 7.78 to 8.91% | 6.41 to 9.81% | 32/32 |

Separately summarized warm process medians were 2.752 ms for A (middle half 2.545 to 3.065 ms) and 2.531 ms for B (2.364 to 2.841 ms). Pairing before taking medians gives different quantities from subtracting or dividing these columns. The [process data](../scripts/explorer/raw/reader-paired/processes.csv) retain both. Median paired absolute savings ranged from 114 to 317 µs across processes. B tied or lost on 28 of the 1,024 individual warm comparison pairs. No measurements were trimmed.

**Position matters.** The median within-process gap between BA and AB was 2.38 percentage points. In separate AA and BB processes the second warm read was typically about 1% slower. The first tree remained alive through the second call. Memory use, cache state and scheduling may differ between positions. As a sensitivity check, if second position multiplies both durations by the same factor, taking the geometric mean of the two order-specific median B/A ratios within each process cancels it. This gives a 7.26% median reduction (middle half 6.88 to 7.60%). The constant-factor assumption is unverified.

| Order | First dense pair | Warm | Positive first pairs | Positive warm process medians |
|---|---:|---:|---:|---:|
| AB, B vs A | 8.37% | 5.93% | 16/16 | 32/32 |
| BA, B vs A | 4.06% | 8.55% | 15/16 | 32/32 |
| AA, second vs first | 3.44% | −0.94% | 8/8 | 1/8 |
| BB, second vs first | 5.13% | −1.06% | 8/8 | 0/8 |

Cold here means the first dense pair after module and stylesheet initialization in a fresh process. Only its first call is a first read. Comparing just those first positions gives 3.256 ms for A and 2.826 ms for B in **different** groups of 16 processes. The [duplicate controls](../scripts/explorer/raw/reader-paired/control_processes.csv) show the second-position effect changes sign between cold and warm. Pooling these phases would hide that change.

## What the harness holds fixed

- [Injection](../scripts/explorer/reader-paired/inject.py) checks the previous study's saved production reader against the checkout and compares the surrounding code for both versions. Both original `Fields::table` bodies run under different names in one scratch copy of core. A common thread-local branch at table entry selects the body. Setting the selector is outside the clock. Branch cost and the combined code layout are inside this benchmark. There is no language, dependency or shipping change.
- The [harness](../scripts/explorer/reader-paired/paired.rs) loads the prior [96-row fixture](../scripts/explorer/reader-hosts/main.luau), bundled conversation-list, avatar, count-bubble and stylesheet. The rows are synthetic. The real components materialize all rows in a scroll column. Each process uses one module VM, after separate stylesheet setup. A real switch update alternates the selection on successive draws. Each draw evaluates Luau once. Both reads take a reference to the **same** returned value on the same thread, with the same stylesheet, empty list windows, normal non-strict policy and no previous tree.
- Each clock encloses only `node::read_view`, including validation and building the typed tree. Separate `view_us` covers `run_view` once. Setup, updates, comparisons, destruction of the returned trees, logging, layout and presentation are outside the read intervals. No guest or renderer was needed.
- Both reads must succeed with equal nodes under Rust's derived tree equality, matching counts, no diagnostics and no retained list builders. The harness checks state and lens reads, walks the stack tree for 96 ordered `inbox.open` actions and checks the sole selected ID. Replay verifies 1,397 nodes per read. Two [negative trials](../scripts/explorer/raw/reader-paired/refusals.jsonl) used the same release executable on modified disposable inputs. A selection stuck at 1 failed when 2 was expected. A misspelled field triggered the diagnostic guard. Neither produced a timing receipt. These are fixture-specific agreement checks.
- Four seven-draw pilots stayed separate. All 48 official launches completed. The six-launch sequence AB, AA, BA, BA, BB, AB and its reverse repeated four times. In each comparison process the initial order reverses on draws 1 and 2 modulo four. Controls keep one reader throughout. Draw 0 is cold, 1 and 2 settle, and 3 through 34 are warm. Each comparison process has eight warm pairs per order and selected ID combination. The [full comparison](../scripts/explorer/raw/reader-paired/samples.csv) and [duplicate observations](../scripts/explorer/raw/reader-paired/controls.csv) include settling draws.
- Apple M4 Max, macOS 27.0.1 arm64, Rust 1.100.1, Cargo release with thin LTO and 16 codegen units, locked offline dependencies. Base 3315d225 included prior local changes. [Build details](../scripts/explorer/raw/reader-paired/paired-environment.log) include the executable digest. The [source snapshot](../scripts/explorer/raw/reader-paired/sources.json.gz) covers the compared bodies, fixture, key core inputs, manifests, lockfile and generated files. The coordinated slot was short and the [one-minute system load](../scripts/explorer/raw/reader-paired/launches.csv) remained high at 75.13 to 87.49. Across eight adjacent six-launch blocks, block median warm savings ranged from 6.79 to 8.06%. This is one machine and session with no CPU affinity or frequency control.

## Offline verification

From the checkout or extracted kit with Python 3.10+ and assertions enabled, run the following. Only the study scripts and their sibling raw directory are needed. The [report](../scripts/explorer/reader-paired/report.py) reconstructs the injected files, verifies source hashes, order, completions, semantic receipts and refusal evidence, then regenerates all six tables in memory and compares them with their saved versions. The tests include an isolated ZIP extraction and deliberate corruption. Replay verifies records without executing Rust.

```sh
S=scripts/explorer/reader-paired
(cd scripts/explorer/raw/reader-paired && shasum -a 256 -c SHA256SUMS)
python3 -IB "$S/report.py"
python3 -IB "$S/test_report.py" -v
python3 -IB "$S/dispersion.py"
```

## Repeating the measurement

Use the matching full checkout, including the archived reader-hosts inputs and cached dependencies. Use a new directory outside the checkout. The original run cloned a warm APFS cache. Omit the copy on a filesystem without cloning. Run steps separately under the local check runner with a 270-second limit per command. In a coordinated run the timing owner supplies `live.go` once other jobs are quiet. Record into fresh output only.

```sh
S=scripts/explorer/reader-paired
D=$(mktemp -d)
mkdir -p "$D/project/target" "$D/out"
cp -cR target/release "$D/project/target/"
python3 -IB "$S/stage.py" "$D/project"
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
build_core() {
    cargo build --release --locked --offline --manifest-path "$D/project/Cargo.toml" \
        --target-dir "$D/project/target" -j 6 -p moonframe-core "$@"
}
build_core --lib
python3 -IB "$S/inject.py" "$D/project"
build_core --bin reader_pairs
cp "$D/project/target/release/reader_pairs" "$D/reader_pairs"
shasum -a 256 "$D/reader_pairs"
python3 -IB "$S/record.py" "$D" --directory "$D/out" --pilot
touch "$D/live.ready"
# Pause here until the timing owner creates "$D/live.go".
python3 -IB "$S/record.py" "$D" --directory "$D/out"
touch "$D/live.release"
python3 -IB "$S/report.py" --directory "$D/out" --write
python3 -IB "$S/refusals.py" "$D" --directory "$D/out"
python3 -IB "$S/report.py" --directory "$D/out"
python3 -IB "$S/seal.py" "$D" "$D/out"
```

The original run kept sanitized `paired-*.log` command output in the seal, including the binary digest from the release build. See [summary.csv](../scripts/explorer/raw/reader-paired/summary.csv) for the underlying quartiles, ranges and signs.
