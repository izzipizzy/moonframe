# Where the review worker spends its time

In the [release capture study](capture-release.md), replay dominated the wait for a preview. A focused release test of the same worker found that reading and checking the returned trees took **19.33 ms** across eight draws. Running the Luau views took **7.61 ms**. The host predicate took **1.08 ms**. Keeping both draws and every check, an experimental helper reduced median worker time by **39%**, from 31.92 to 19.44 ms. The [patch](../scripts/explorer/replay-stages/candidate.patch) stays outside production.

## What ran

One Apple M4 Max, macOS 27.0.1, rustc 1.100.1, arm64 release with thin LTO. On 16 December 2026 the checkout was 3315d225 plus local work. The [provider integration test](../scripts/explorer/replay-stages/worker.rs) drives the original scale journey and console over a private Unix stream, with real workspace wakes, asynchronous review, commit and explicit reload in a temporary project. Four synthetic Luau owners each materialize 96 rows of the shipped conversation list, avatar and count bubble. No renderer, drawing to screen, filesystem watcher or human input is timed. Selection changes use the module's real update message.

Each fresh process requests a preview, changes the selection, gets stale on approval, rejects reuse of that ID, requests a fresh edit from "Draft: " to "Unsent draft: ", approves and verifies the loaded result. Another selection change precedes a fresh undo preview, rejection of the old apply ID, approval of undo and verification of original bytes, content and selection. The selected values are 1, 3, 3, 4, 4 at the five checkpoints. All 16 launches passed, including both controls. There were 48 previews and 156 owner pairs.

The same instrumented executable chose serial or paired batches. The main case used ABBA BAAB with A serial. Four processes per arm gave 12 previews each, clustered in triples with a cold first preview. Each control used ABBA once. No retries, warmup exclusions or outlier removal. One-minute load ranged from 61.37 to 66.37. These small, busy-machine samples describe the run only.

## Boundaries and results

Medians in ms for 96 × 4. [Samples](../scripts/explorer/raw/replay-stages/samples.csv) use microseconds. [Raw events](../scripts/explorer/raw/replay-stages/runs.jsonl) use nanoseconds for the inner clocks.

| Elapsed interval | Serial | Paired |
|---|---:|---:|
| Capture and prepare | 1.69 | 1.64 |
| Replay including predicate | 31.92 | 19.44 |
| Replay range | 29.23–35.72 | 17.61–23.91 |
| Pair construction within replay | 30.61 | 18.01 |
| Ordered host predicate | 1.08 | 1.15 |
| Post-pair remainder | 0.23 | 0.24 |
| Host completion | 0.46 | 0.45 |
| Request through ready reply | 34.16 | 21.62 |

The ready reply includes wake and transport. Approval, publication and reload happen later. Pair construction includes library replacement, batch selection, helper startup and join, and one diagnostic line per owner. The predicate rewrites exactly one expected text per owner, checks whole-tree equality and drops the old tree. The post-pair remainder includes dropping new trees, iteration and clock overhead. There is no third Luau draw in that predicate.

| Sums over owners, median ms | Serial original | Serial candidate | Paired original | Paired candidate |
|---|---:|---:|---:|---:|
| Draw including checks | 15.20 | 15.28 | 17.50 | 16.56 |
| VM setup and rules | 1.01 | 0.96 | 2.13 | 1.30 |
| Run view | 3.82 | 3.79 | 3.92 | 3.85 |
| Read and check tree | 9.72 | 9.60 | 10.70 | 10.45 |

[Per-owner clocks](../scripts/explorer/raw/replay-stages/draws.csv) overlap across threads. They measure wall intervals, so their sums can exceed replay time. Medians are computed independently. Setup includes the candidate interface check. View includes opening the app lens. Read covers checked node conversion on this dense fixture. Draw totals include additional work such as consistency checks, admission accounting and VM destruction. Instrumentation itself costs time. The serial comparison takes the serial branch of the same patched binary.

There is a price for overlapping owners. Total checked read time rose to 21.06 ms. Both arms made 144 bytecode lookups per main journey. Serial missed 10 times, paired missed 32 because every helper starts cold. Median peak footprint from macOS time -l rose from 46.95 to 49.31 MiB and median maximum RSS from 60.18 to 60.71 MiB over four whole processes per arm. These include setup and reload. They cannot bound sandbox memory for other programs. [Controls](../scripts/explorer/raw/replay-stages/controls.csv) gave 4.64 vs 4.06 ms at 8 × 4 and 9.95 vs 9.27 ms at 96 × 1. The single-owner case took exactly the same serial path in both arms, illustrating run variability.

## Decision and limits

The helper gets only owned draws and reconstructs a private library. Each draw still creates the original VM, proves reads and tree against capture, then checks the candidate in a fresh VM. The first half runs on the worker and the second on one scoped helper. Results concatenate in owner order before the unchanged predicate. A failed spawn leaves the tail available for serial execution. A failed join rejects evidence. An earlier owner error takes precedence. Approval still rechecks authority and freshness. The helper can do speculative work even if the first half fails.

The trial uses a single process-wide nonblocking atomic permit, a minimum of four owners and an available-parallelism check. Contention falls back to serial. A second simultaneous sandbox can consume another module memory allowance (64 MiB for a regular mod), native memory and thread stack. Before shipping, pass a shared concurrency and memory budget through the worker context and test overlapping clients, cancellation, pressure and OS thread failures. This trial did not inject OS failures or establish fairness. Avoid skipping original replay or reusing live state to save time.

The clean candidate applied separately without probes. [Focused tests](../scripts/explorer/raw/replay-stages/stages-checks.log) passed 61 core cases and one provider identity case, with two manual measurements ignored. Added tests cover permit contention, five owners in nonalphabetic order, incomplete grants, later failure, first-error precedence and stale state. The [first probe attempt](../scripts/explorer/raw/replay-stages/stages-instrument.log) stopped on an ambiguous insertion point before writing. The corrected probe anchors on the previous checked view. All reported measurements used the corrected build.

## Offline replay

From a checkout or extracted kit with the study, raw files and review-scale/{record,verify}.py, run the following. Python 3.10+ with assertions is required. The verifier regenerates all five tables from the transcripts, verifies 29 selected input hashes and reconstructs the clean patch and probes. The snapshot covers the changed code and key inputs, not the full Cargo tree. The release executable hash is in the JSONL header and build log.

```sh
S=scripts/explorer/replay-stages
(cd scripts/explorer/raw/replay-stages && shasum -a 256 -c SHA256SUMS)
python3 -IB "$S/report.py"
python3 -IB "$S/costs.py"
python3 -IB "$S/test_report.py" -v
```

## Repeat the experiment

Use the matching full checkout with cached locked dependencies, macOS time -l and fresh scratch space. Run each check under the project rail with a 270-second timeout. The target copies below are optional APFS clones. Stage only into private directories since unrelated workspace files are symlinked. The probes and patch operate only on the two copied crates. Use the actual executable path from Cargo in place of WORKER_PATH.

```sh
S=scripts/explorer/replay-stages
D=$(mktemp -d)
mkdir -p "$D/project/target" "$D/checks/target" "$D/out"
cp -cR target/release "$D/project/target/"
cp -cR target/debug "$D/checks/target/"
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
python3 -B "$S/candidate.py"
patch --dry-run -p1 < "$S/candidate.patch"
for folder in project checks; do
    python3 -B "$S/stage.py" "$D/$folder"
    patch -d "$D/$folder" -p1 < "$S/candidate.patch"
done
python3 -B "$S/instrument.py" "$D/project"
cargo test --locked --offline --manifest-path "$D/checks/Cargo.toml" --target-dir "$D/checks/target" -j 4 -p moonframe-core -p moonframe-providers --lib -- workspace::capture:: window_agent::proposal::module::tests --test-threads=1
cargo test --release --locked --offline --manifest-path "$D/project/Cargo.toml" --target-dir "$D/project/target" -j 6 -p moonframe-providers --test replay_stages --no-run
cp WORKER_PATH "$D/worker"
# Signal only when the measurement window is available.
touch "$D/live.go"
python3 -IB "$S/collect.py" "$D" --directory "$D/out"
python3 -IB "$S/report.py" --directory "$D/out" --write
python3 -IB "$S/report.py" --directory "$D/out"
```

A post-seal combined verification command initially failed at shell parsing (`syntax error near unexpected token 'name,files'`) because the wrapper interpolated a formatting function. The corrected invocation passed all 20 checksums, the table replay, four offline tests including ZIP extraction and scoped rustfmt checks. Neither invocation ran a timing case.
