# Release-mode review of four conversation lists

## What ran

The [debug study](capture-budget.md) found the compact Debug size check
took longer than the first tree copy. This follow-up uses Cargo release,
16 codegen units and thin LTO on the same development Mac. The two arms
share an executable within each host. A private copy of the current core
chooses between the historical bounded Debug write and the current counter.
The only selector is a process-local OnceLock inside the check. Its first
use reads the environment, verifies debug assertions are off and writes
one marker to stderr. That one-time cost remains in the first capture.
Later calls include a lookup and branch. Both baseline and candidate
worker replays use the same guard as their host.

The [existing test journey](review-scale.md) uses the real conversation
list, count bubble, avatar and stylesheet. Each pane has 96 synthetic rows.
The four owners have independent Luau state. The private terminal previews
a draft label change. A click on the last pane must invalidate the first
approval. Reusing the ID must fail. A new preview must apply and reload
through the watcher, preserving selection. After a different selection,
undo must reject the earlier ID and require a new approval. The tests
check every pane and exact file contents, including restoration. No
desktop window, human reviewer or external mailbox is involved.

## Findings

All eight host processes completed, including all 24 previews, both
watcher reloads per process and fresh undo. The two independent release
tests for the inclusive byte limit and formatting parity also passed.
For the four-pane case, every optimized capture took less time than
every baseline capture on its own host. **All 24 captures were below
8.33 ms, including the baselines.** The highest observed capture was
6.91 ms before and 2.62 ms after. Other work on a frame could still
use the remaining time.

[Release medians](../scripts/explorer/raw/capture-release/summary.csv) in ms,
six previews per cell. Each stage has its own median.

| Stage | GPUI before | GPUI after | Rune before | Rune after |
| --- | ---: | ---: | ---: | ---: |
| Capture | 5.365 | 2.171 | 4.701 | 2.292 |
| ↳ Collection | 4.872 | 1.780 | 4.309 | 1.797 |
| ↳ Preparation | 0.447 | 0.390 | 0.433 | 0.420 |
| Worker replay | 46.160 | 42.331 | 39.968 | 39.584 |
| Completion | 0.580 | 0.596 | 0.541 | 0.513 |
| Command to ready | 52.267 | 45.380 | 45.306 | 42.416 |

The [isolated split](../scripts/explorer/raw/capture-release/core.csv)
confirms the size guard was more expensive than the first copy. On 96
rows, the new guard and copy now have similar costs. Medians below are
in µs for a single tree.

| List | Logical rows | Debug bytes | Old guard | New guard | First copy |
| --- | ---: | ---: | ---: | ---: | ---: |
| Dense | 8 | 111,017 | 51.67 | 12.21 | 10.79 |
| Dense | 96 | 1,306,967 | 604.81 | 139.67 | 135.40 |
| Virtual | 1,024 | 867,822 | 404.67 | 89.58 | 82.38 |

The one-minute system load average fell from 306.16 to 260.55 over
the run immediately after compilation. It includes the preceding heavy
builds and cannot establish the instantaneous CPU contention during a
preview. Avoid extrapolating to a quiet machine, ranking hosts or
inferring a worker speedup from these few launches. Worker replay still
dominates end-to-end time.

## Timing boundaries

The run starts with the unchanged core split test. It times the bounded
formatter, production check and deep copy into an Arc on one checked tree.
The test compares byte counts before timing. It alternates the order of
the checks, then measures the copy. Setup, equality and disposal are
outside those clocks. The first pass of each case warms the tree. The
remaining 12 repeats share the process. The core test has no selector.

Each host then runs baseline, optimized, optimized, baseline in fresh
processes, Rune before GPUI. Each process yields three successful previews,
followed by a stale decision, apply and fresh undo respectively. Window
capture includes eligibility, state collection, checking, copying and
preparing the job. Worker replay includes the baseline, candidate and tree
predicate. Completion is the second window callback including revalidation.
Reply measures issuance through ready, including scheduling. Decisions,
publication, reload and frame delivery are outside preview timing.

[Samples](../scripts/explorer/raw/capture-release/samples.csv) are in µs.
[Process records](../scripts/explorer/raw/capture-release/processes.csv)
include elapsed seconds and system load averages at both ends, with the
executable SHA-256. The one-minute average includes recent build work.
These are small samples, with two independent launches per host and arm.
8.33 ms is a window-work reference. No frame presentation was measured.

## Build and replay

The raw logs retain an initial whole-core build that reached the 270 s cap,
a GPUI dependency warm-up deliberately stopped at 100 s for another timing
window and a failed first host build. The scratch tree initially omitted
the bundled documentation directory used by three include directives.
The staging script now links it. The next GPUI build linked successfully
but a change to the running shell script produced a stray command after
Cargo exited. A fresh run of the finished script succeeded and the copied
test executable listed exactly the requested GPUI test. The initial staging
hash predates the focused copy's explicit core-test bypass. The actual
selector is archived as `selector.rs` in the input snapshot.

Use an empty temporary directory outside the checkout. The script stages
a private workspace manifest and core. The focus step copies the two hosts
and removes unrelated test registrations with cfg(any()). It verifies
the three measurement modules against the originals. Unused helper
warnings in the scratch crates are expected. Selected source inputs,
the exact selector, Cargo manifests, scripts and hashes are recorded
in the [raw directory](../scripts/explorer/raw/capture-release). The
source snapshot does not include the whole workspace or compiled binaries.

From the same checkout (3315d225 plus local work) on macOS, the following
commands use APFS copies of the prewarmed release cache. The core and Rune
builds used a second cache while GPUI linked. The test wrapper uses the
existing file-list linker to handle large object counts. Copy the three
executables Cargo prints into the private directory as core, gpui and rune.

```sh
D=$(mktemp -d)
S=scripts/explorer/capture-release
mkdir -p "$D/project/target" "$D/spare" "$D/output"
cp -cR target/release "$D/project/target/"
cp -cR target/release "$D/spare/"
python3 -B "$S/stage.py" "$D/project"
python3 -B "$S/focus.py" "$D"
export CARGO_INCREMENTAL=0
cargo test --manifest-path "$D/project/Cargo.toml" --target-dir "$D/spare" --release --locked --offline -j 4 -p moonframe-core --lib --no-run
bash "$S/build.sh" "$D" gpui
JOBS=8 bash "$S/build.sh" "$D" rune "$D/spare"
```

After copying each executable to its private path, run the two independent
core guards and check the registered tests. The live.go file coordinates
a quiet measurement period. Use it in a new standalone run only once the
machine is ready. The study refuses to overwrite existing records.

```sh
"$D/core" --test-threads=1
"$D/gpui" --list
"$D/rune" --list
touch "$D/live.go"
python3 -B "$S/measure.py" --directory "$D/output" --record "$D"
```

To replay the recorded results from the extracted evidence archive, run
the following from its root. The optional `--live-inputs` switch requires
the original source checkout. Ordinary replay uses archived input hashes.

```sh
(cd scripts/explorer/raw/capture-release && shasum -a 256 -c SHA256SUMS)
python3 -B scripts/explorer/capture-release/measure.py
python3 -B scripts/explorer/capture-release/test_measure.py
python3 -B scripts/explorer/capture-release/test_archive.py
```
