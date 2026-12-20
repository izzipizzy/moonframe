# Serial checked Luau reader

The checked reader now scans each ordinary table in a single mlua callback traversal. In release mode, the first instrumented comparison showed **20.3% less table scan time**. The first clean trial was inconclusive. In a separately scheduled repeat with the same executable hashes, the new reader won **20 of 24 pairs** with a **4.36% median paired reduction** in worker replay. The production file matches the tested candidate byte for byte. No helper thread or new authority was introduced.

| Dense 96 × 4, clean repeat | Original median ms | Candidate median ms |
|---|---:|---:|
| Worker, all 72 previews per arm | 32.40 | 31.63 |
| First preview, later refused as stale | 33.56 | 33.08 |
| Fresh apply preview | 31.76 | 30.88 |
| Fresh undo preview | 30.31 | 29.26 |
| Request to ready reply | 34.81 | 33.97 |

The pooled medians give a **2.35%** reduction in replay. The paired estimate first takes the median of three previews within each launch, then compares adjacent launches. The two calculations answer different questions. See [individual previews](../scripts/explorer/raw/reader-replay/repeat.csv), [paired medians](../scripts/explorer/raw/reader-replay/pairs.csv) and [repeat transcripts](../scripts/explorer/raw/reader-replay/repeat.jsonl). The repeat saw a one-minute load of 59.89–70.11. All 80 processes across both runs passed the full scripted journey, 240 previews total. This evidence covers one Mac, one shared component family and worker response time. It cannot establish presentation speed or a general gain for every script.

## What changes

The [clean patch](../scripts/explorer/reader-replay/candidate.patch) changes only the ordinary table branch in [Fields::table](../crates/moonframe-core/src/read/fields.rs). In the pinned mlua 0.12.3 Luau build, both TablePairs::next and Table::for_each in src/table.rs use lua_rawiter. The former saves a cloned key and establishes a stack guard for every step. The callback keeps the table on the stack and avoids the extra key reference. Neither traversal asks the script for its iterator or defaults. No table is cached or reused. The script can return mutable tables, proxies or arbitrary keys on each read.

The closure stops on the first rejection. It retains the actual structured error locally across mlua's callback boundary because converting it through a string would discard the diagnostic path, line, suggested key and value. Genuine mlua failures still use the normal conversion. Exact key bytes, raw source line lookup, maximum index and sparse position checks, proxy handling, strict validation and list reuse rules stay intact.

## Safety evidence

The two new unit tests exercise raw traversal in the presence of throwing metatables, sparse positions, changed values, a table used as its own key, fractional positions, boolean keys, first-error order and successful reads after errors. Existing tests cover proxy behavior, invalid UTF-8, exact source lines and suggestions, limits, mutation of retained and mutable rows, strict diagnostics, revalidation and approval identity. [Focused results](../scripts/explorer/raw/reader-replay/reader-tests.log) were 121 core tests passed, two manual benchmarks ignored and one provider test passed.

A separate [scratch differential test](../scripts/explorer/reader-replay/differential.rs) injected the original reader alongside the clean candidate. Both read the same 1,024 input patterns, then each table was mutated and frozen and read again. All 2,048 results matched for acceptance, named fields, positions, values, line and initials, or the entire error message and diagnostic detail. Cases included cyclic references, over-limit false slots, unknown and invalid byte keys, sparse arrays, non-integral and table keys, functions and throwing metatables. This finite test is evidence for the raw iterator substitution. The safety argument also depends on keeping the original validation logic and the pinned binding's iteration semantics.

To repeat the differential check after the builds and measurements described below, use only the private checks copy. Re-running prepare restores the clean candidate there.

```sh
python3 -IB "$S/differential.py" "$D/checks"
cargo test --locked --offline --manifest-path "$D/checks/Cargo.toml" --target-dir "$D/checks/target" -j 4 -p moonframe-core --lib -- read::fields::tests::both_scans_match_for_raw_values_and_diagnostics --exact --test-threads=1
python3 -IB "$S/prepare.py" "$D/checks" candidate
```

## Timing design

The first tests ran on 16 December 2026 on an Apple M4 Max with macOS 27.0.1 and rustc 1.100.1, release with thin LTO. One arm uses the captured original reader. The other uses the clean candidate including its two unit tests. All four release executables are serial. The helper from [replay-stages](replay-stages.md) is absent from the measured crates. The study reuses its controller driver, timing boundaries and dialogue checks. The worker drives the real trusted console, workspace, VM, review and writes in disposable projects with synthetic owners around the shipped Luau conversation list. The main case materializes four lists of 96 rows. Each launch checks stale approval after a selection change, consumed identity rejection, a fresh approved draft label change, verified load, a second selection change and fresh undo with restoration of exact bytes, content and selection. Selection uses module messages and reload is explicit. This is a scripted worker test without a renderer, human decision or measured frame.

A is baseline and B is candidate. The instrumented case runs ABBA BAAB, the clean case runs BAAB ABBA twice, and the instrumented 8 × 4 and 96 × 1 controls each run ABBA. The clean executables retain only the existing controller and journey timings. Each fresh process contributes three correlated previews, stale, apply and undo, in that order. The first has a cold bytecode cache. No samples are trimmed. The ready reply includes capture, replay, completion and wake transport. Approval, write and reload occur later.

In the instrumented pair, read_us sums the node::read_view intervals for original and candidate across owners. fields_us sums Fields::table intervals across those same draws, including setup and any use during the Luau view. These counters overlap and must not be added or subtracted as exclusive stages. tables counts all table scans in that draw scope. The dense component uses no retained row callbacks. Timers and diagnostics affect this pair. Use clean.csv for the end-to-end effect. Table units are microseconds except counts, process bytes, load averages and process seconds.

## First result and follow-up decision rule

The first 32 launches all passed. At a one-minute load of 256.67–278.67, the main probe saw 14,232 scans per preview in both arms. Median time spent in those scans fell from 12.25 to 9.77 ms (20.3%). Checked reads fell from 30.85 to 28.05 ms (9.1%), and replay from 52.70 to 49.16 ms (6.7%). The 8 × 4 and 96 × 1 controls saw 7.1% and 8.4% faster checked reads. Replay went from 5.00 to 5.16 ms and from 9.17 to 8.64 ms respectively. Neither control has more than two launches per arm.

The first clean comparison **did not confirm a benefit**. Median replay went from 48.98 to 49.18 ms, ready reply from 52.13 to 52.56 ms, and only five of eight adjacent pairs favored the candidate. Median peak footprint was 47.10 vs 47.02 MiB. The single-process time ranges overlap widely. See [clean data](../scripts/explorer/raw/reader-replay/clean.csv) and [first-run statistics](../scripts/explorer/raw/reader-replay/reader-effects.log).

**Decision recorded 20:33 PST on 16 December 2026, before the second measurement slot.** Keep the initial result intact. Repeat exactly six ABBA BAAB blocks of clean 96 × 4 with the same two binary hashes, 48 fresh launches without optional stopping. For each launch take the median of its three worker replay times. Pair adjacent launches, and compute 100 × (1 − candidate / baseline) per pair. Require at least 18 of the 24 pairs to improve and at least 3% median paired reduction to consider landing, alongside successful journeys and semantic checks. This is a practical screening criterion, not a statistical confidence bound. The two runs stay separate.

## Reproduce offline

Keep the three sibling study directories reader-replay, replay-stages and review-scale together with raw/reader-replay in the extracted kit. Only Python 3.10+ with assertions and the checksum utility are needed.

```sh
S=scripts/explorer/reader-replay
(cd scripts/explorer/raw/reader-replay && shasum -a 256 -c SHA256SUMS)
python3 -IB "$S/verify_reader.py"
python3 -IB "$S/effects.py"
python3 -IB "$S/repeat.py"
python3 -IB "$S/test_reader.py" -v
```

## Repeat with a full matching source tree

Use the 3315d225 checkout plus the local work represented in the captured inputs, macOS time -l, the locked Cargo cache and an isolated writable scratch directory. The snapshot holds 32 selected inputs including both readers, generated probes and the worker. Rebuilding also requires the full source tree and dependency cache. prepare.py accepts either reader version in the checkout and materializes the selected one from the snapshot. It copies core and providers and links other workspace directories. Limit writes to the copied crates. The example uses optional APFS cache clones. Run each command through the rail with timeout 270. Execute each release build separately, copying the executable path printed by that Cargo command to the specified name before the next build reuses its path.

```sh
D=$(mktemp -d)
S=scripts/explorer/reader-replay
mkdir -p "$D/project/target" "$D/checks/target" "$D/out"
cp -cR target/release "$D/project/target/"
cp -cR target/debug "$D/checks/target/"
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
python3 -IB "$S/prepare.py" "$D/checks" candidate
cargo test --locked --offline --manifest-path "$D/checks/Cargo.toml" --target-dir "$D/checks/target" -j 4 -p moonframe-core -p moonframe-providers --lib -- read::fields:: node::read:: workspace::capture:: data::proxy:: list_window strict_ window_agent::proposal::module::tests --test-threads=1
```

| prepare.py arguments after the script path | Output name in D |
|---|---|
| "$D/project" baseline --profile | baseline |
| "$D/project" candidate --profile | candidate |
| "$D/project" baseline | clean-baseline |
| "$D/project" candidate | clean-candidate |

```sh
# First build shown. Repeat with the remaining three rows above.
python3 -IB "$S/prepare.py" "$D/project" baseline --profile
cargo test --release --locked --offline --manifest-path "$D/project/Cargo.toml" --target-dir "$D/project/target" -j 6 -p moonframe-providers --test replay_stages --no-run
cp CARGO_EXECUTABLE_PATH "$D/baseline"
# Once all four builds are ready
python3 -IB "$S/serial.py" "$D" --check
# Only after the timing window opens
touch "$D/live.go"
python3 -IB "$S/serial.py" "$D" --directory "$D/out"
python3 -IB "$S/verify_reader.py" --directory "$D/out" --write
python3 -IB "$S/verify_reader.py" --directory "$D/out"
# Second window, retaining exactly the same binary hashes
touch "$D/live2.go"
python3 -IB "$S/repeat.py" --directory "$D/out" --collect "$D" --write
```
