# From the checked Luau tree to a Metal command buffer

**All 432 measured clicks linked to the actual Metal commit of the observed image.** That includes 384 warm clicks across eight fresh GPUI and eight fresh Rune processes on the same VirtualMac2,1 guest (macOS 27.2, 26B123). None of the 16 first dense views yielded an ID. Their timing rows retain the view and color observations with blank Metal fields. No process or outlier was discarded.

The production reader shortened the checked traversal in six of eight GPUI launches and all eight Rune launches. Only four GPUI and six Rune launches had shorter post-to-commit medians for the matched differences. The screen label moved earlier in five and four launches respectively. **This run does not establish a consistent visible speedup.**

## Warm measurements

Milliseconds, eight processes per host, 12 pairs per process. A and B are medians of process medians for the previous and production readers. The last two columns use the paired difference A − B within each process before summarizing across processes. Positive means less time with production. Subtracting the two arm medians gives a different statistic.

| Host | Interval | A | B | Paired median [Q1, Q3] | Positive launches |
| --- | --- | ---: | ---: | ---: | ---: |
| GPUI | Checked read | 4.746 | 3.799 | +0.281 [0.017, 1.061] | 6/8 |
| GPUI | Read end to commit | 13.651 | 16.166 | −1.921 [−2.867, −1.030] | 1/8 |
| GPUI | Post to commit | 27.405 | 26.686 | +0.217 [−0.947, 2.000] | 4/8 |
| GPUI | Commit to display label | 24.408 | 24.360 | +1.255 [0.374, 1.801] | 7/8 |
| GPUI | Post to display label | 49.733 | 49.340 | +0.549 [−0.518, 1.787] | 5/8 |
| Rune | Checked read | 2.569 | 2.297 | +0.268 [0.210, 0.476] | 8/8 |
| Rune | Read end to commit | 5.682 | 5.452 | +0.175 [−0.028, 0.299] | 5/8 |
| Rune | Post to commit | 22.832 | 19.353 | +1.965 [0.464, 2.604] | 6/8 |
| Rune | Commit to display label | 30.194 | 30.750 | −0.421 [−1.186, −0.006] | 2/8 |
| Rune | Post to display label | 50.381 | 49.375 | −0.018 [−0.206, 0.320] | 4/8 |

GPUI's read difference varied with order (AB −0.291 ms, BA +1.367 ms). Rune gave +0.155 and +0.482 ms. A shorter post-to-commit interval coincided with an earlier display label in 45 of 50 GPUI pairs and 37 of 55 Rune pairs. These associations include scheduling and input phase. The instrumented development profile, single guest and eight launches per host limit generalization. [Diagnostics](../scripts/explorer/raw/reader-submit/report.log) retain the dispersion, target splits and guest load.

GPUI logged 234 acquisitions and 234 output commits. Rune logged 1,930 acquisitions and 1,926 output commits. Of these, 216 per host were identified by the first matching click samples. Rune had one other commit between post and read end on 53 clicks (46 warm), GPUI had none. There were **zero other observed output commits between read end and the matched commit** on either host. This is why the first commit after post would be an unreliable join.

Every linked drawable had a presented handler and every reported presentedTime was zero. The observer saw the colors a median 13.032 ms (GPUI) and 13.179 ms (Rune) before the stream display label across warm clicks. No display deadline or scanout time can be inferred. Across 1,824 clock brackets, maximum width was 7.417 µs and the largest deviation outside a bracket was 0.334 ns or less. Median probe setup inside commit took 55 µs on GPUI and 53 µs on Rune.

## What establishes identity

The [display study](reader-display.md) recorded the Luau read and a visible color transition. The [offset experiment](reader-offset.md) varied input timing. Here the [Metal probe](../scripts/explorer/frame-submit/Submit.m) writes an ID into the drawable itself. The observer reads that ID and the selected-state color from the **same locked ScreenCaptureKit pixel buffer**. A nearby commit without a matching code does not qualify.

1. In each instrumented process the probe assigns increasing sequence numbers to drawables returned by CAMetalLayer.nextDrawable. It tracks the drawable texture and the command buffer that requests its presentation. Records include the process ID, sequence and Metal drawableID. The last two IDs serve different purposes.
2. Inside the intercepted commit, the probe appends a 192 × 16 physical pixel blit to that command buffer. The 32-bit stripe encodes prefix 0xD3, a 12-bit sequence and its 12-bit complement at six pixels per bit. The stripe is to the right of the center click patch. The measurement timestamps the call immediately before forwarding to the original Metal command-buffer commit. The probe retains both hook entry and return. It also records acquisition, present request, drawable present call, completion callback and any presented handler.
3. The foreground guest app is checked against the top regular window under the pointer. The [observer preparation](../scripts/explorer/reader-submit/prepare.py) incorporates the guarded decoder from [frame-submit](frame-submit.md). The first complete matching image must show all 85 sampled points in the new color. The decoder runs on that image, keeping the code, location and sampling stride. It never waits for a later image to get a better tag. No screenshots leave the guest.
4. [Replay](../scripts/explorer/reader-submit/metal.py) checks the prefix, complement, position, increasing sequence within the process, unique event kinds, request following the read, forwarding of commit, present call by observation time and successful completion with the expected stripe size. Missing tags or incomplete records leave blank timing cells. Conflicting or reversed identity fails verification. The control uses the same color and stripe decoder without loading the probe.

The probe enables a non-framebuffer-only layer, copies the stripe, installs callbacks and adds logging. The hook entry to forwarded commit interval covers part of that extra work. It is not a correction for all probe costs. A color change establishes the reader's alternating selection. The linked buffer is the one sampled for that change. Earlier unobserved buffers might have contained the same selection.

[intervening.csv](../scripts/explorer/raw/reader-submit/intervening.csv) counts other observed drawable commits per click. post_to_end covers post inclusive to read end exclusive. end_to_tag covers read end inclusive to the tagged commit exclusive. Empty cells mean no link. These counts cover only command buffers seen by this probe.

### Pilots and controls

The initial script transformation matched both a diagnostic and a marker receipt. [The failed preparation](../scripts/explorer/raw/reader-submit/initial-payload.log) stopped before deployment. Requiring a calibration field restricted the match to the receipt. Guest connection retries during wake are in start.log.

An initial untagged control and tagged pilot used the original eight-bit frame number with an eight-bit complement and eight pixels per bit. Rune acquired 243 drawables in that pilot, close to the 255 limit. Before measured launches we widened the number and complement within the same stripe footprint. The new Rune pilot reached 255. Both versions linked every pilot click (54 per version), with zero false IDs in each untagged control (56 observations per version). Neither pilot contributes to the measured summaries. Files suffixed 8 preserve that first version. Replay reconstructs the older sources with generate(sources, wide=False) and the measured version with wide=True.

### Clocks and boundaries

Raw logs preserve native guest Mach ticks and the guest timebase. The only Metal probe clock change is from Core Animation microseconds to Mach ticks for event stamps. The presentedTime value, if a handler returns, stays in microseconds. Missing handlers remain blank and a returned zero stays zero. The [clock verifier](../scripts/explorer/reader-submit/timeline.py) is copied unchanged from reader-display. It brackets Core Animation clock readings between Mach timestamps on both sides of every checked view, as well as at observer readiness, post and color verification. It allows one tick plus 2 ns for conversion. The observer callback witness is taken after patch verification. A stream displayTime label can be in the future at that point. Signed differences are retained.

- Post to commit starts at the tick immediately before posting mouse down. Read to commit starts at the return from node::read_view. Both end at the tick immediately before calling the underlying Metal commit. They include all intervening work, including probe overhead.
- Commit to marker ends at the matching sample's displayTime label. Commit to callback ends at the patch witness. Neither measures physical scanout. Command-buffer completion is a callback observation. Submission, a requested input gap, display refresh deadlines and physical presentation are distinct.
- In [samples.csv](../scripts/explorer/raw/reader-submit/samples.csv) the first 20 columns reproduce the reader-display schema. target_ns is the requested interval after the preceding display label. sequence is the decoded ID. drawable is the Metal ID. commit_us is an absolute timestamp. hook_us, call_us and complete_us are durations from hook entry to forwarding, forwarding to return and forwarding to completion callback. [coverage.csv](../scripts/explorer/raw/reader-submit/coverage.csv) includes pilots, controls and every measured process. Raw JSONL keeps the complete observed event lists, including unselected drawables.

### Matched comparisons

One process runs one host with both traversals. A is the previous pairs reader and B the production for_each reader. Each actual draw reads one Luau view. The [fixture](../scripts/explorer/reader-hosts/main.luau) uses 96 synthetic conversations with the shipped components. Replay requires the expected selection, ordered action checks, 1,397 nodes, 96 actions, zero diagnostics, one dense draw per click and agreement with the visible marker.

Host order reverses each round. GPUI's initial readers follow ABBABAAB and Rune's the complement. The same sequence or its complement repeats within each launch. Draw 0 is the first dense view. Three clicks settle. Warm draws 4–27 give six quartets. Pair the first and third observations and the second and fourth in each quartet to match selection. Each pair shares a requested 100 or 108.333333 ms gap from the prior display label. The gap alternates by quartet and reverses halfway through the launches. These are targets for starting a post, not guarantees of exact timing.

[pairs.csv](../scripts/explorer/raw/reader-submit/pairs.csv) records durations, A − B and 100 × (1 − B/A) for the same pairs. Positive means less time with production. [deltas.csv](../scripts/explorer/raw/reader-submit/deltas.csv) checks that the difference at read end plus the read-to-commit difference gives the post-to-commit difference. Adding the remaining difference gives the total. [launches.csv](../scripts/explorer/raw/reader-submit/launches.csv) takes medians within each process. [summary.csv](../scripts/explorer/raw/reader-submit/summary.csv) reports medians across launches, with quartiles from each sorted half. These medians need not add.

## Reproduction

A checkout or extracted kit needs just Python 3.10+ with assertions and the two new directories for offline checks. The tests reconstruct all CSVs from actual observations, reject corrupted receipts and exercise replay in another isolated ZIP.

```sh
S=scripts/explorer/reader-submit
(cd scripts/explorer/raw/reader-submit && shasum -a 256 -c SHA256SUMS)
python3 -IB "$S/report.py"
python3 -IB "$S/test_report.py" -v
python3 -IB "$S/context.py"
```

For new measurements use the full matching checkout, an exclusive initially suspended moonframe-cast guest with input and recording permissions, and the original reader-display hosts.tar. Alternatively rebuild that payload using the [original instructions](reader-display.md) through the package step and pass its fresh evidence directory to prepare.py with --base. The scripts preserve both binaries verbatim and verify every base file. This run used the original macOS arm64 development binaries with core at optimization level 3, external packages at level 2 and debug information and incremental compilation disabled. The [manifest](../scripts/explorer/raw/reader-submit/payload.sha256) lists deployed input hashes. The compressed source snapshot includes the original and generated probe, decoder, driver, fixture, instrumented reader and relevant module code.

Use a new directory D outside the checkout. Each step runs separately with the local rail runner and a 270-second limit. Keep command output in W as payload.log for preparation and action-name.log for guest steps. Run finish after the session even if a batch fails. Retain any failed attempts separately before retrying.

```sh
S=scripts/explorer/reader-submit
W="$D/live"
R="$D/out"
mkdir -p "$W" "$R"
(cd "$W" && tar xf "$BASE_TAR" && shasum -a 256 -c payload.sha256)
python3 -IB "$S/prepare.py" "$W" --directory "$R"
python3 -IB "$S/report.py" --directory "$R" --inputs
# Pause for exclusive guest handoff and live.go in D.
python3 -IB "$S/guest_submit.py" "$W" start
python3 -IB "$S/guest_submit.py" "$W" deploy
# Repeat separately for batch=control, pilot, first and second.
python3 -IB "$S/guest_submit.py" "$W" "$batch"
python3 -IB "$S/report.py" --directory "$W" --batch "$batch"
python3 -IB "$S/guest_submit.py" "$W" finish
cp "$W"/{control,pilot,first,second}.jsonl "$R/"
python3 -IB "$S/report.py" --directory "$R" --write
python3 -IB "$S/context.py" "$R"
python3 -IB "$S/seal.py" "$W" "$R"
python3 -IB "$S/report.py" --directory "$R"
```
