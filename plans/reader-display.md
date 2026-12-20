# From a guest click to the checked Luau tree and window marker

**The checked read got faster. The click-to-marker comparison showed no consistent benefit.** The production reader saved a median 212 µs on GPUI and 209 µs on Rune. It took less time in seven of eight launches on each host. The total interval to the matching display label was longer by 726 µs on GPUI and 122 µs on Rune. These totals describe one virtual display session, with no causal claim of a regression.

## Results

All 16 measured windows completed 27 clicks each, giving 432 verified interactions and 448 dense draws including the initial views. The two pilots passed separately. All warm comparisons remain, including the slowest draws. The table shows medians across eight launches per host. A is the previous reader and B is production. Compute each saving and percent on the matched draws before taking medians. The last column counts positive **percentage** medians by launch.

| Host | Interval | A, ms | B, ms | Saved, µs | Reduction | Positive |
|---|---|---:|---:|---:|---:|---:|
| GPUI | Post to view | 10.245 | 11.315 | −326 | −3.96% | 4/8 |
| GPUI | View | 1.583 | 1.833 | 12 | 0.99% | 5/8 |
| GPUI | Read | 3.592 | 3.029 | 212 | 7.65% | 7/8 |
| GPUI | Combined | 5.104 | 4.755 | 172 | 4.36% | 7/8 |
| GPUI | Read to marker | 42.593 | 43.247 | −260 | −0.58% | 3/8 |
| GPUI | Total | 58.679 | 59.324 | −726 | −1.26% | 2/8 |
| Rune | Post to view | 15.145 | 9.742 | −364 | −0.53% | 4/8 |
| Rune | View | 1.271 | 1.194 | −6 | −0.65% | 3/8 |
| Rune | Read | 3.106 | 2.849 | 209 | 7.54% | 7/8 |
| Rune | Combined | 4.356 | 4.032 | 217 | 4.97% | 7/8 |
| Rune | Read to marker | 35.873 | 36.140 | −102 | −0.28% | 3/8 |
| Rune | Total | 54.641 | 49.639 | −122 | −0.28% | 3/8 |

Rune illustrates why the pairing matters. Its separate total medians differ by 5 ms in favor of B, yet only 48 of 96 matched warm pairs had an earlier B label. A and B can occupy different time ranges within a launch. A ratio of separately summarized values discards those pairings.

**Did the same draw win both comparisons?** Of 67 GPUI pairs with a faster B read, just 26 also had an earlier B marker. On Rune it was 34 of 76. Measuring from the post through the end of the read changes the condition. The marker arrived earlier in 29 of 44 such GPUI wins and 42 of 47 on Rune. These are descriptive counts. The controls do not isolate the cause of timing variation before view entry or after tree construction.

The arithmetic means across all 96 warm pairs per host give an additive cross-check. GPUI lost 447 µs before view entry, lost 99 µs during view plus read and lost 90 µs after the read, for 636 µs longer overall. Rune lost 54 µs, saved 175 µs and lost 167 µs, for 45 µs longer overall. Selector differences averaged under 1 µs. Values are independently rounded. The [untrimmed observations](../scripts/explorer/raw/reader-display/report.log) include a 78.69 ms GPUI total in launch 4 draw 7 and an 88.05 ms Rune total in launch 8 draw 25, both B.

Read reductions had middle halves of 5.38 to 10.04% on GPUI and 6.52 to 8.73% on Rune. Splitting by A earlier versus B earlier gave 6.04 vs 7.38% and 10.23 vs 7.00% respectively. Middle halves for the total crossed zero on both hosts. This is a single macOS 27.2 VirtualMac2,1 session with one 1280 × 720 point screen. Guest one-minute load ranged from 24.9 to 69.7 at launch. Guest agent handshakes initially reset on resume, then recovered before deployment. The guest files were verified and removed, the prior application and cursor restored, and the machine suspended and released.

**Clock check.** All 1,824 measured calibration brackets passed. The timebase was 125/3 ns per tick. The largest distance outside a bracket was 0.34 ns rounded up. The widest bracket was 68.75 µs. On all 384 warm draws the patch had already been verified before its display label, by a median 13.53 ms on GPUI and 13.57 ms on Rune. As a sensitivity check, ending the interval at that callback witness instead gave a 1.475 ms longer paired median on GPUI (3/8 earlier) and a 0.298 ms shorter one on Rune (5/8 earlier). The [diagnostic script](../scripts/explorer/reader-display/context.py) reproduces this calculation. Neither endpoint yields a consistent improvement across the two hosts.

## What the clocks measure

The [previous live comparison](reader-alternate.md) alternated the checked reader inside a running process. This study connects the intervals on **each draw**. The same click produces the ordered state change, the checked tree and a color change. The dataset distinguishes the label on a ScreenCaptureKit sample from the time the observer verified its color.

| Interval | Start | End |
|---|---|---|
| Post to view | Last Mach tick sampled before posting mouse down | Entry to Module::run_view |
| View | Entry to Module::run_view | Luau returns its view |
| Switch | View returned | Immediately before node::read_view |
| Read | Immediately before node::read_view | Checked read returned |
| Read to marker | Checked read returned | First complete stream sample with the expected patch, using its displayTime label |
| Total | Mouse post timestamp | Same sample's displayTime label |

**Combined** adds view and read on each draw. The selector switch has its own interval, so post to view + combined + switch + read to marker equals total in integer ticks. Post to view includes posting the down/up events, event delivery and work preceding view construction. Read to marker includes instrumentation after the read, remaining host work and the stream's timestamp convention. No reliable per-draw submit ID was available. This experiment cannot separate GPU, queue and compositor time or establish physical presentation.

### Clock calibration

The [scratch Rust probe](../scripts/explorer/reader-display/probe.rs) and [Swift observer](../scripts/explorer/reader-display/observer.py) use mach_absolute_time in the same macOS guest. Each app read has a CACurrentMediaTime observation between Mach ticks just before the view and another just after the checked read. The scratch-only macOS declaration links the two system clocks directly. The guest observer makes equivalent measurements at readiness, mouse post and after verifying each visible patch. The runner records the guest's mach_timebase_info numerator and denominator once per launch. No host timestamps enter the comparison.

[Replay](../scripts/explorer/reader-display/timeline.py) converts tick intervals to microseconds only after subtraction. It checks each Core Animation clock reading in integer nanoseconds against its bracket, with one Mach tick plus 2 ns allowed for conversion. [calibration.csv](../scripts/explorer/raw/reader-display/calibration.csv) preserves both raw bounds, the timebase, the sampled clock value, bracket width and distance outside the bracket. This checks agreement of the guest clocks. It cannot calibrate away a stream label's lead or lag.

The observer verifies the frontmost PID and the uppermost regular window at the click location. It posts mouse down and up, then requires all 85 sampled locations in a 64-point strip to match the new green or magenta state. It keeps a small nonactivating panel animating in the guest so composition continues. The raw receipt records the post bracket, the tick after both posts, display label, matched state and callback bracket. The first callback tick follows the color check, before the receipt is emitted. It is later than callback entry. The signed field callback_display_us subtracts the label from that tick. A negative value means the observer already had a matching image before the time on its label. See also [the drawable study](frame-submit.md). No screen images leave the guest.

### Matching and interpretation

The temporary app uses the [96-row fixture](../scripts/explorer/reader-hosts/main.luau) and the bundled conversation-list, count-bubble, avatar and stylesheet. Synthetic conversations are materialized in one scroll column. The fixture alternates between two selections. The probe verifies ordered inbox.open action IDs and checks the selected ID against module state. Replay requires 1,397 checked nodes, zero diagnostics, 96 rows, exactly one dense read per click and agreement with the expected visible patch. It also checks the initial shell draw and the sequence of all logs at shutdown. This verifies the selected row semantically and the strip visually. It cannot verify every row's pixels.

A uses the prior Table::pairs traversal. B uses production Table::for_each. The scratch copy contains the [same dual reader](reader-paired.md) with one common table-entry branch. Each draw runs one traversal. GPUI starts successive launches with A B B A B A A B. Rune uses the complement. Each launch repeats that eight-position sequence or its complement starting with its assigned reader. Host order reverses each round. Each arm appears four times at every draw position per host. Draw zero is the first dense view, with no click. Draws 1 to 3 settle. Warm draws 4 to 27 supply 12 comparisons per launch. In each group of four, compare 1 against 3 and 2 against 4. The two draws in a pair have the same selection. Each combination of order and selection contributes three pairs per launch.

[samples.csv](../scripts/explorer/raw/reader-display/samples.csv) includes cold and settling draws. [pairs.csv](../scripts/explorer/raw/reader-display/pairs.csv) gives warm A and B durations, A − B in microseconds and 100 × (1 − B/A). Positive means B finished sooner for that interval. [deltas.csv](../scripts/explorer/raw/reader-display/deltas.csv) preserves all signed differences on the same pair, including the cumulative difference at read completion. [launches.csv](../scripts/explorer/raw/reader-display/launches.csv) takes medians of each column within each process. [summary.csv](../scripts/explorer/raw/reader-display/summary.csv) summarizes those eight process medians per host, using the median of each half for quartiles. Medians do not add. The decomposition holds on each pair and in arithmetic means. No normalization by view speed, display cadence or load.

## Reproduction

From the checkout or extracted kit with Python 3.10+ and assertions enabled, the following commands need only the new script and raw directories. The [offline tests](../scripts/explorer/reader-display/test_report.py) create a standalone ZIP, extract it and exercise reconstruction and corruption checks without the original checkout or guest.

```sh
S=scripts/explorer/reader-display
(cd scripts/explorer/raw/reader-display && shasum -a 256 -c SHA256SUMS)
python3 -IB "$S/report.py"
python3 -IB "$S/test_report.py" -v
python3 -IB "$S/context.py"
```

For new measurements use the matching full checkout, previous reader-hosts and reader-paired study inputs, cached dependencies and an exclusively reserved moonframe-cast guest with input and recording permissions. The 17 December 2026 build used Rust 1.100.1 on macOS 27.0.1 arm64, base 3315d225 plus local changes. Cargo used the development profile, core at opt-level 3 and external packages at 2, with debug information and incremental compilation disabled. The same executable per host runs both arms. Source inputs, prepared modules, the compiled observer's source, fixture, manifest and lockfile are in sources.json.gz. [payload.sha256](../scripts/explorer/raw/reader-display/payload.sha256) lists deployment hashes.

Use a fresh coordination directory D outside the checkout. The APFS copy is optional. Run each command separately through the workspace check runner with a 270-second limit. Keep logs in W using the build or action name and .log, including payload.log for package.py. The guest wrapper waits for explicit authorization through native.release and live.go and starts the machine in the background. The session saves and restores its previous active app and pointer. Run finish even if an earlier step fails. Preserve any failed records under separate names before another attempt.

```sh
S=scripts/explorer/reader-display
W="$D/live"
R="$D/out"
mkdir -p "$W/project/target" "$R"
cp -cR target/debug "$W/project/target/"
python3 -IB "$S/stage.py" "$W/project"
bash "$S/build.sh" "$W" gpui
bash "$S/build.sh" "$W" rune
touch "$D/live.built"
python3 -IB "$S/package.py" "$W" --directory "$R"
python3 -IB "$S/report.py" --directory "$R" --inputs
# Pause until the timing coordinator records native.release and live.go in D.
python3 -IB "$S/guest_display.py" "$W" start
python3 -IB "$S/guest_display.py" "$W" deploy
# Repeat separately for batch=pilot, batch=first and batch=second.
python3 -IB "$S/guest_display.py" "$W" "$batch"
python3 -IB "$S/report.py" --directory "$W" --batch "$batch"
python3 -IB "$S/guest_display.py" "$W" finish
cp "$W"/{pilot,first,second}.jsonl "$R/"
python3 -IB "$S/report.py" --directory "$R" --write
python3 -IB "$S/context.py" "$R"
python3 -IB "$S/seal.py" "$W" "$R"
python3 -IB "$S/report.py" --directory "$R"
```
