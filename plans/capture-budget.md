# Where shared component capture spends time

A review of the shipped conversation list with four 96-row consumers
still took about 20 ms on the window after [the previous
study](review-scale.md#alternating-comparison). It left two costs bundled
together, the 4 MiB admission check and the first deep copy of each tree.

## What changed

The guard counts compact Rust Debug bytes. This is a work bound. A heap
measurement or sum of string lengths would miss repeated nested fields,
escaping and punctuation. An initial split on one dense 96-row tree put
the old guard near 3.8 ms and the copy near 0.5 ms. The change targets
the guard before the copy. Nothing new runs in the view or redraw path.

[budget.rs](../crates/moonframe-core/src/workspace/capture/collect/budget.rs)
counts the fixed labels, delimiters and absent options in common stacks,
text, lists and their visual properties. Exhaustive destructuring makes a
new field a compile error until accounted for. Present options add the
extra punctuation and use the original bounded formatter for their payloads.
Variable text, styles with values, action data and unknown variants still
use Rust's Debug implementation. Nothing caches counts between draws.
The original checked subtraction rejects overflow before cloning. The same
guard covers portable, edit and worker replay. Grants, state, revision,
draw equality and immutable tree ownership are unchanged.

The fast path depends on Rust's [compact derived Debug punctuation](https://doc.rust-lang.org/std/fmt/trait.Debug.html#stability). A compiler
or manual formatting change must pass byte-for-byte length parity tests.
These include Unicode, control escapes, nested action data, an unoptimized
variant, mixed lists and the exact 4 MiB boundary. The timing fixture also
checks each real tree at its full byte count and one byte below.

## Study design

The isolated core test takes the same Luau owner template as review-scale,
mounts it directly as the shell with messaging enabled, and loads the shipped
component, avatar, count bubble and stylesheet. Each case reuses one live
checked tree. It alternates the order of the old counting sink and production
guard and then times the first deep copy into an Arc. Equality checks,
destruction, fixture setup and reading state are excluded. Pass zero warms
the tree. The next 12 passes are repeated samples of one process. They
cannot be treated as independent window launches.

The host comparison repeats dense 96 × 4 using the previous study's
optimized executables as baseline. Each host runs one process at a time,
old, new, new, old. Each launch supplies one preview for stale rejection,
one for apply and a third for fresh undo. The earlier review-scale parser
checks the full conversation with the private terminal, selected rows,
reused IDs, watcher reload results and positive timings. The Rust journey
also checks exact source bytes, incomplete grants and unaffected consumers.
The window capture spans eligibility, collection, revalidation and job
preparation. Completion measures the second callback. Worker time and
command-to-ready latency are separate. Approval, file writes, watcher
reloads and frames are outside preview timings. These are headless debug
test hosts with synthetic conversations and scripted decisions.

## Measurements

![Budget checks and all 24 captures](../scripts/explorer/figures/budget.png)

In [the isolated split](../scripts/explorer/raw/capture-budget/core.csv),
the dense 96-row guard fell from 5.76 ms to 1.36 ms. The copy took 0.77 ms.
Each cell is a median in ms for one tree. The three cases had identical byte
counts under the reference formatter and the new counter.

| List | Rows in data | Debug bytes | Full formatting | New guard | First copy |
| --- | ---: | ---: | ---: | ---: | ---: |
| Dense | 8 | 111,017 | 0.479 | 0.113 | 0.065 |
| Dense | 96 | 1,306,967 | 5.762 | 1.363 | 0.771 |
| Virtual | 1,024 | 867,822 | 3.787 | 0.892 | 0.510 |

[Host medians](../scripts/explorer/raw/capture-budget/summary.csv) in ms
cover six previews per arm and host, two launches with three decisions each.
The four panes materialized 384 rows in every preview. The original
[individual measurements](../scripts/explorer/raw/capture-budget/samples.csv)
retain the phase and launch. Stages have separate medians.

| Stage | GPUI before | GPUI after | Rune before | Rune after |
| --- | ---: | ---: | ---: | ---: |
| Capture | 23.41 | 9.22 | 27.18 | 9.73 |
| ↳ Collect | 22.01 | 7.80 | 25.59 | 8.21 |
| ↳ Prepare | 1.42 | 1.42 | 1.63 | 1.52 |
| Worker replay | 195.61 | 186.24 | 222.49 | 201.32 |
| Completion | 1.46 | 1.45 | 1.48 | 1.39 |
| Command to ready | 220.58 | 197.94 | 251.37 | 213.42 |

Every new capture was shorter than every baseline capture on the same
host. **Four of six captures per host still exceeded 8.33 ms**, down from
six. The remaining collection work includes the first copy and variable
field formatting. The worker still dominates perceived preview latency.
The check also runs on replay, but these small samples cannot establish a
worker speedup. No actual desktop frame times or human choices were measured.

The shared machine's one-minute load average was 35.25 at the isolated run.
Treat the absolute times as debug observations. The two builds used the same
selected review-scale sources except the guard integration in `collect.rs`,
plus the new source and tests. Other workspace changes outside that snapshot
were possible. The same-process reference comparison controls for that.

All eight host journeys succeeded. The raw directory retains the first core
pilot without the required messaging capability, the corrected original pilot
and the new guard pilot. None contributes to the tables. The first corruption
test correctly caught a dropped sample but expected a different exception
type. The saved failed check and corrected passing check document that fix.

## Reproduction

Use the same macOS debug configuration as review-scale. From the repository
root run the following commands. Retain the lib-test executable Cargo prints
after each build. The first two host builds go to a private output directory
as `optimized-gpui` and `optimized-rune`. There are no new dependencies.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked --offline -j 4 -p moonframe-core --lib -- workspace::capture:: --test-threads=1
cargo test --locked --offline -j 2 -p moonframe-core --lib -- workspace::capture::collect::tests::scale::split --ignored --nocapture --test-threads=1
cargo test --locked --offline -p moonframe --no-default-features --features markdown,alacritty,docs,messaging,studio --lib --no-run -j 5
cargo test --locked --offline -p moonframe-rune --lib --no-run -j 5
```

For a new comparison, `OLD` must hold the original review-scale optimized
executables. Their SHA-256 values are checked against that study's headers.
`NEW` holds the newly built host executables. `CORE` is the path to the
core lib-test executable. The archive stores source inputs and hashes,
excluding binaries and the rest of the workspace. Use a fresh output
directory to keep earlier measurements intact.

```sh
S=scripts/explorer/capture-budget
D=$(mktemp -d)
"$CORE" --exact workspace::capture::collect::tests::scale::split --ignored --nocapture --test-threads=1 >"$D/core.log" 2>&1
python3 -B "$S/verify.py" --directory "$D" --record "$OLD" "$NEW"
```

For offline replay keep the existing review-scale scripts and raw headers
alongside this study. Snapshot mode checks recorded input hashes. The default
mode additionally requires the live source to match the measured version.
The tests include deliberate corruption of the core sequence, binary identity,
timing fields and review outcomes.

```sh
S=scripts/explorer/capture-budget
(cd scripts/explorer/raw/capture-budget && shasum -a 256 -c SHA256SUMS)
python3 -B "$S/verify.py" --snapshot
python3 -B "$S/verify.py"
python3 -B "$S/test_verify.py"
python3 -B scripts/explorer/review-scale/verify.py --snapshot
python3 -B scripts/explorer/review-scale/repeat.py
```
