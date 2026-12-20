# Checked Luau reads in live GPUI and Rune windows

**This run did not establish a consistent speedup on either host.** The production reader won four of eight matched GPUI launches and five of eight Rune launches. Dispersion was large enough that the GPUI comparison even changes sign depending on how launches are grouped. The [earlier serial worker result](reader-replay.md) covers a different workload and build.

## Checked reads

Times below are milliseconds inside `node::read_view`. Each cell summarizes eight fresh application launches per arm. Cold is the first dense view in a process. Warm takes the median of ten further reads in that process after two settling switches. Brackets show the middle half of launch values, using the median of each half. The last column counts launch pairs where the production median was lower.

| Host and phase | Prior traversal | Production traversal | Warm wins |
|---|---:|---:|---:|
| GPUI cold | 5.84 [4.65, 6.63] | 4.96 [3.92, 5.64] | |
| GPUI warm | 3.80 [3.22, 4.92] | 4.83 [3.19, 4.94] | 4/8 |
| Rune cold | 5.95 [4.61, 6.88] | 5.86 [4.23, 6.01] | |
| Rune warm | 4.81 [3.21, 5.34] | 4.81 [3.94, 4.89] | 5/8 |

[Adjacent pairs](../scripts/explorer/raw/reader-hosts/pairs.csv) give a second view. Compute 100 × (1 − production / prior) on each pair of warm launch medians. Positive means a faster production read.

| Host | Median reduction | Middle half | Full range |
|---|---:|---:|---:|
| GPUI | +0.97% | −28.07% to +11.19% | −81.61% to +28.72% |
| Rune | +4.75% | −9.35% to +7.48% | −53.37% to +11.74% |

The paired percentage and the ratio of the two column medians answer different questions. For example, GPUI round six measured 3.06 ms before and 5.56 ms after, while round five measured 4.33 and 3.08 ms. All pairs remain. The [launch table](../scripts/explorer/raw/reader-hosts/launches.csv) includes guest load, extrema and within-launch quartiles.

An exploratory check of the separate Lua view interval also found substantial variation. GPUI's warm per-launch median view time ranged from 1.35 to 2.49 ms in the prior arm and 1.42 to 2.60 ms in production. Across the 16 launches on each host, Pearson correlation between view and read medians was 0.94 for GPUI and 0.97 for Rune. This does not identify a cause. No normalization or exclusions were applied. One Rune read in each arm exceeded 8.33 ms, including a 43.57 ms prior read. No warm GPUI read exceeded that threshold. These intervals cover only one part of a frame. See the [diagnostic output](../scripts/explorer/raw/reader-hosts/hosts-context.log).

## What ran

On 16 December 2026, a macOS 27.2 VirtualMac2,1 with four vCPUs, 8 GB and a 1280 × 720 point display ran both live windows. The host built from 3315d225 plus local work with rustc 1.100.1. Cargo dev used opt-level 3 for moonframe-core, the workspace's level 2 for external packages including mlua, and the normal dev level for the renderer crates. Debug information and incremental compilation were disabled. Debug assertions remained enabled. This is a matched development build study. Release-mode costs and other machines could differ.

The [scratch driver](../scripts/explorer/reader-hosts/stage.py) redirects the real window_agent example to a temporary app. Its only core clock surrounds `Module::run_view` and `node::read_view` in crates/moonframe-core/src/module.rs. Elapsed wall intervals come from consecutive Rust Instant stamps. A line with node count, problem count and nanoseconds is emitted after the second clock. The measurement excludes host layout, rendering and presentation. The build used the two read/fields.rs texts from the previous study, checked against its before.rs and after.rs scratch copies. Only that file changes between arms of each renderer. No shipping sources or prior evidence were edited.

The [Luau fixture](../scripts/explorer/reader-hosts/main.luau) creates 96 synthetic conversations and uses the shipped conversation-list, avatar, count-bubble and stylesheet. Omitting the virtual list ID makes the whole scrollable column materialize. A 64-point strip toggles the first two selections. The same state sets its color and supplies the selection to the list. All rows are rebuilt even when only two rows change. The fixture measures one dense live owner, unlike the four owners with separate baseline and candidate replay in the worker study.

A guest-only ScreenCaptureKit observer verifies the foreground PID and uppermost window at the click point before posting guest mouse-down and mouse-up. For each post it waits for the expected alternating strip color at 85 locations in a later complete screen sample. Its small animated panel keeps the virtual compositor active. Only numeric receipts and counters leave the guest. The [samples](../scripts/explorer/raw/reader-hosts/samples.csv) column `selected` follows the verified strip state. It does not independently check every row's pixels. The display times are supporting evidence for real updates, with no claim about physical scanout.

The [pilot](../scripts/explorer/raw/reader-hosts/pilot.jsonl) covered each host and arm once. The [first](../scripts/explorer/raw/reader-hosts/first.jsonl) and [second](../scripts/explorer/raw/reader-hosts/second.jsonl) measured batches each ran four rounds. Host order alternates by round, and each host runs adjacent arms in AB, BA, BA, AB order twice in total. A is prior. B is production. Each fresh window ran with --no-user and separate temporary state and cache paths. All 32 measured launches completed, with 384 verified clicks and one 1,397-node checked draw per click. There were no problems. The pilot and shell draws stay separate from the 416 reported observations. Two initial data-sealing checks flagged the temporary-name template in the archived clang wrapper and the diagnostic that quoted its prefix. Both logs are retained. The completed seal excludes the literal template from path detection.

## Offline verification

The two sibling folders reader-hosts and raw/reader-hosts under scripts/explorer suffice for offline replay with Python 3.10+ and assertions enabled. The [manifest](../scripts/explorer/raw/reader-hosts/SHA256SUMS) includes 33 files. The replay checks build and transfer hashes, source transformations, run order, counts, timing boundaries, display receipts and all derived CSVs. The tests also extract a minimal ZIP and reject changed data and summaries.

```sh
S=scripts/explorer/reader-hosts
(cd scripts/explorer/raw/reader-hosts && shasum -a 256 -c SHA256SUMS)
python3 -IB "$S/report.py"
python3 -IB "$S/context.py"
python3 -IB "$S/test_report.py" -v
```

## Repeating the live study

Use a matching full checkout, cached dependencies and an isolated scratch directory. The source snapshot is selective. A rebuild also needs raw/reader-replay/sources.json.gz, presentation/clang, presentation/marker.swift and drain-window/transfer.py. The scratch tree copies core and the example crate and links unchanged crates. Run the following from the checkout, wrapping each check and build separately under the rail timeout. The cache clone is optional on APFS. Use a fresh output directory to preserve the original study.

```sh
S=scripts/explorer/reader-hosts
D=$(mktemp -d)
mkdir -p "$D/project/target" "$D/results"
cp -cR target/debug "$D/project/target/"
bash "$S/build.sh" "$D" gpui baseline
bash "$S/build.sh" "$D" gpui candidate
bash "$S/build.sh" "$D" rune candidate
bash "$S/build.sh" "$D" rune baseline
python3 -IB "$S/package.py" "$D" --directory "$D/results"
```

Use only the dedicated, previously suspended moonframe-cast guest with existing screen capture and event permissions. Coordinate the two handoff files with the owner of that machine before starting. The transfer uses the private NAT interface and checks hashes at both ends. The runner compiles the observer in the guest. Run finish after collection or interruption to restore the previous guest app and cursor, verify the payload, remove the private folder, suspend and release. Confirm suspension and no reservation via Sheprd's machine list.

```sh
python3 -IB "$S/guest.py" "$D" start
python3 -IB "$S/guest.py" "$D" deploy
python3 -IB "$S/guest.py" "$D" pilot
python3 -IB "$S/guest.py" "$D" first
python3 -IB "$S/guest.py" "$D" second
python3 -IB "$S/guest.py" "$D" finish
cp "$D"/{pilot,first,second}.jsonl "$D/results/"
python3 -IB "$S/report.py" --directory "$D/results" --write
python3 -IB "$S/report.py" --directory "$D/results"
```
