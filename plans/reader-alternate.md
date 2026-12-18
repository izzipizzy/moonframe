# Alternating checked readers in live Luau windows

**Production reduced the median paired checked-read time by 9.50% in GPUI and 7.23% in Rune.** This held in eight of eight GPUI launches and seven of eight Rune launches. All 16 measured native windows completed, with 432 verified guest clicks and 448 dense draws. The measured work ends before host layout and paint. These numbers cannot establish a whole-frame or presentation improvement.

## Results

Each row summarizes eight warm launch medians. A is the previous reader and B is production. The two duration columns are milliseconds. Savings and percentages come from matched draws, so dividing or subtracting the two column medians yields a different statistic.

| Host | Interval | A | B | Paired saving | Reduction | Middle half | Positive launches |
|---|---|---:|---:|---:|---:|---:|---:|
| GPUI | View | 2.250 | 1.589 | 7 µs | −0.63% | −11.71 to 7.64% | 4/8 |
| GPUI | Read | 4.462 | 3.629 | 245 µs | 9.50% | 4.61 to 11.38% | 8/8 |
| GPUI | Combined | 6.821 | 5.884 | 305 µs | 8.29% | 2.16 to 12.90% | 6/8 |
| Rune | View | 1.150 | 1.190 | 27 µs | 2.62% | −7.29 to 11.53% | 5/8 |
| Rune | Read | 2.736 | 2.665 | 203 µs | 7.23% | 4.85 to 10.21% | 7/8 |
| Rune | Combined | 3.872 | 3.844 | 235 µs | 6.55% | 2.66 to 10.36% | 6/8 |

The sign of the paired percentage can differ from the paired absolute change because relative changes weight each observation by its own baseline. The GPUI view row is an example. The view runs before the reader switch. It varied too much to attribute differences to the current reader.

- **Order and selection.** For warm checked reads the reductions were 6.07% with A earlier and 8.83% with B earlier on GPUI. Rune gave 8.27% and 6.09%. Splitting by selection gave 10.02% and 7.91% on GPUI and 9.08% and 6.58% on Rune. The effect was less consistent for combined time, particularly on GPUI where A earlier gave 1.18% versus 8.80% with B earlier. The deterministic sequence balances position and selection but cannot eliminate carryover.
- **Variation.** GPUI's read reduction ranged from 2.03 to 12.88% across launches. Rune ranged from −0.12 to 17.50%. B won 65/96 individual GPUI read pairs and 76/96 Rune pairs. Leaving any single launch out puts the median reduction between 9.03 and 9.96% on GPUI and between 6.71 and 7.76% on Rune. The first dense read, summarized separately over four different processes per arm, was 3.032 vs 2.470 ms for GPUI and 2.615 vs 2.592 ms for Rune. These first reads lack within-process matching.
- **Tails.** The slowest combined warm intervals were 19.69 ms on GPUI (A, launch 8, draw 7) and 11.75 ms on Rune (A, launch 2, draw 5). Of 96 warm draws per arm, 39 in each GPUI arm exceeded 1/120 second for these two steps alone. On Rune four A and three B intervals did. These counts describe time spent in two functions, not missed frames. See the [untrimmed diagnostics](../scripts/explorer/raw/reader-alternate/offline.log).
- **Conditions.** The guest was a VirtualMac2,1 running macOS 27.2. Guest one-minute load at measured launch ranged from 14.33 to 41.85. The host was an Apple M4 Max on macOS 27.0.1. Its one-minute load fell from 123.33 before guest startup to 14.44 after suspension. This was a single variable-load session on 16 December 2026. Do not compare absolute times between renderers as a renderer ranking.

## Experiment

The [previous live study](reader-hosts.md) compared separate processes for each reader. The [paired core study](reader-paired.md) used the very same Luau value twice and detected a second-read effect. Here, each live window uses **one checked traversal per dense draw**. This removes the duplicate read and shares the process, VM, window, build and workload between readers. Each click still evaluates the view anew. There is no claim that two different draws have identical allocations or VM history.

The disposable window_agent example mounts the same [96-conversation Luau fixture](../scripts/explorer/reader-hosts/main.luau). Synthetic data feeds the shipped conversation-list, avatar, count-bubble and stylesheet. The fixture intentionally materializes the scroll column. Clicking its 64-point strip toggles the selected conversation between 1 and 2 and changes the strip from magenta to green and back.

[Staging](../scripts/explorer/reader-alternate/stage.py) reuses the paired study's exact combined Fields source. A selects the previous table.pairs traversal. B selects production table.for_each. Both run through a common thread-local branch, with the rest of the reader and the host unchanged between arms. [Clock code](../scripts/explorer/reader-alternate/probe.rs) sets the selector only for the checked read and returns it to production immediately. One process-local draw index on the window thread advances only on the dense owner. The one-node shell is recorded separately.

- **View** is elapsed wall time around Module::run_view. The reader for this draw has yet to be selected. A timing difference here can reflect noise or earlier activity in the same process.
- **Read** is elapsed wall time around node::read_view, including the common branch, normal validation and the live previous-tree argument.
- **Combined** adds both nanosecond intervals on the same draw before comparing draws. The selector, semantic checks, output, layout, painting and presentation lie outside these clocks.

After each read the probe walks the stack tree. It asserts that the action IDs for inbox.open occur in increasing order and compares the selected row against module state. [Replay](../scripts/explorer/reader-alternate/report.py) requires 96 actions, the expected selection, 1,397 checked nodes, zero diagnostics, correct index and reader, one initial dense draw and one dense draw per click with matching final logs. This checks semantic outcomes. It does not compare two independently produced full trees on the same draw.

### Display receipts

The initial [observer](../scripts/explorer/presentation/marker.swift) is archived as payload/marker.swift, SHA-256 `63523a0168e6579fe6504c622d398dac5ebfbc90fa329a8b3f373766bd998a68`. The first Rune pilot saw the expected checked tree but the click at (640, 28) timed out without another read. Its [numeric record](../scripts/explorer/raw/reader-alternate/pilot-top.jsonl) and host diagnostics are retained. The [adjustment](../scripts/explorer/reader-alternate/lower.py) moves the verification patch and click 16 points farther down the same strip and adjusts the image bound. It preserves the clocks and color test. The resulting source has SHA-256 `b102f1d0afaa0aa9d5f5f27d3a1dc203a5fe5eeca4d39dacd7b1601e5ad2f10f`. Replay reconstructs the adjusted source and checks both hashes. The guest compiles it with swiftc -O -parse-as-library. It requires one 1280 × 720 virtual display, checks that the measured PID is frontmost and owns the top regular window at the point, and then posts a mouse down and up. A small animated nonactivating panel keeps the guest compositor active. No screen images are exported.

In [samples.csv](../scripts/explorer/raw/reader-alternate/samples.csv), post_us is CACurrentMediaTime in microseconds immediately before posting mouse down. display_us comes from the complete ScreenCaptureKit sample's displayTime, converted from ticks by mach_timebase_info. All 85 sampled locations must match the expected alternating patch color and the timestamp must be later than the post. Cold has a visible timestamp and a blank post. The runner waits 250 ms after initial visibility and 65 ms after each receipt before sampling logs. This verifies the visible marker for the selection. It cannot establish physical display latency, full-frame cost or the appearance of every row.

### Pairing and inference

After the initial timeout there are two separate corrected pilot windows and eight measured launches per renderer. Host order alternates by round. GPUI starts with A, B, B, A, B, A, A, B over the eight launches. Rune uses the complement. Within a launch the same eight-position cycle or its complement repeats. This gives each reader four launches at every draw position per host. Draw 0 is the first dense read after initialization. Draws 1 through 3 settle. All remain in the data. Warm estimates use draws 4 through 27.

In each block of four warm draws the first and third have the same selection, as do the second and fourth. Each comparison pairs one A with one B, two clicks apart. Every warm observation is used once per metric. Each process supplies 12 pairs, three per combination of selection and earlier reader. [pairs.csv](../scripts/explorer/raw/reader-alternate/pairs.csv) identifies both draws and their order. [launches.csv](../scripts/explorer/raw/reader-alternate/launches.csv) gives medians over pairs within a launch. The main statistic is 100 × (1 − B/A) calculated on each pair, then summarized by the median within each launch and across launches. Positive means B took less time. Absolute savings use the paired difference A − B. The two arm medians are separate summaries. Quartiles in [summary.csv](../scripts/explorer/raw/reader-alternate/summary.csv) are medians of the lower and upper halves of eight launch values. The eight windows per host are the units for interpretation. All observations, including outliers, remain.

## Verification and repetition

From the checkout or an extracted kit with Python 3.10+ and assertions enabled, these checks need only reader-alternate and its sibling raw directory. They verify sources, schedule, payload and transfer receipts, regenerate all four CSVs and exercise malformed evidence in a separate extracted ZIP.

```sh
S=scripts/explorer/reader-alternate
(cd scripts/explorer/raw/reader-alternate && shasum -a 256 -c SHA256SUMS)
python3 -IB "$S/report.py"
python3 -IB "$S/test_report.py" -v
python3 -IB "$S/context.py"
```

A new run needs the matching full checkout, reader-hosts and reader-paired inputs, cached dependencies and an exclusively reserved, initially suspended moonframe-cast guest with permission for guest input and recording. The original macOS arm64 build used Rust 1.100.1 and the development profile, with moonframe-core at opt-level 3, external dependencies at opt-level 2, debug information and incremental compilation off. There is one executable per host. GPUI enables gpui,messaging. Rune enables rune. The [build script](../scripts/explorer/reader-alternate/build.sh) uses the previous study's clang file-list wrapper. The [payload](../scripts/explorer/raw/reader-alternate/payload.sha256) lists executable hashes. The compressed source snapshot includes the compared traversals, instrumented module, driver, relevant manifests, fixture and observer.

Run each step separately through the local check runner with a 270-second limit. Set D to a fresh coordination directory outside the checkout. APFS cloning is optional. Save command output to the named step's log in W. Only use the background guest after both coordinator markers arrive.

```sh
S=scripts/explorer/reader-alternate
W="$D/live"
R="$D/output"
mkdir -p "$W/project/target" "$R"
cp -cR target/debug "$W/project/target/"
python3 -IB "$S/stage.py" "$W/project"
bash "$S/build.sh" "$W" gpui
bash "$S/build.sh" "$W" rune
touch "$D/live.built"
python3 -IB "$S/package.py" "$W" --directory "$R"
python3 -IB "$S/report.py" --directory "$R" --inputs
# Wait for perf.release and live.go in D.
python3 -IB "$S/guest_alternate.py" "$W" start
python3 -IB "$S/guest_alternate.py" "$W" deploy
# Apply the recorded marker adjustment before the corrected pilot.
python3 -IB "$S/lower.py" "$W" "$R"
# Repeat the next two commands separately for pilot, first and second.
# Wait for native.final in D before first and second.
python3 -IB "$S/guest_alternate.py" "$W" "$batch"
python3 -IB "$S/report.py" --directory "$W" --batch "$batch"
# Restore the guest even if an earlier batch fails.
python3 -IB "$S/guest_alternate.py" "$W" finish
cp "$W"/{pilot,first,second}.jsonl "$R/"
python3 -IB "$S/report.py" --directory "$R" --write
python3 -IB "$S/context.py" "$R"
python3 -IB "$S/seal.py" "$W" "$R"
python3 -IB "$S/report.py" --directory "$R"
```

The earlier guest reservation ran long. During the wait both headless test-window alternatives compiled in scratch. Neither ran. The archive retains their source in unrun.json.gz and their build logs for provenance. All reported data are from guest windows. Guest startup needed repeated agent handshakes before deployment. The first seal check flagged the literal directory pattern in the archived fallback redaction code. The final seal recognizes that literal and keeps the original diagnostic. The guest session restored the prior frontmost application and cursor, removed its private folder, suspended and released the machine. The private host target clone was removed.

The log names for build and guest steps are gpui.log, rune.log, deploy.log, pilot.log, first.log, second.log and finish.log. Sealing sanitizes paths and writes SHA256SUMS. Use fresh output paths because the scripts refuse to replace existing records.
