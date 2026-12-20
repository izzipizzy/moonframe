# What the Mac reports without a visible window

**We can measure a render deadline and GPU completion on a detached Metal layer. Physical presentation remains unverified for GPUI and Rune.** The native controls created no application window, posted no input, read no pixels, requested no permissions and used no VM. A detached layer avoids the risk of a supposedly hidden window becoming visible. Launching a real host window requires a separate, explicit step on a dedicated Mac.

## Native controls

Mac16,5, macOS 27.0.1 (26A434), Apple clang 21, ARC and -O2. Four fresh processes per mode, in link/manual, manual/link, link/manual, manual/link order. Each drew alternating clears on a 64 × 64 CAMetalLayer without a superlayer or delegate. [Raw controls](../scripts/explorer/raw/reader-hardware/) include the binaries' digests and separate pilot records. The machine had heavy concurrent compilation and reported resource contention (OS error 35) near the 07:53–07:55 PST runs. These numbers characterize the availability of timing signals under that load. They cannot rank renderers or estimate steady-state latency.

| Mode | Processes | Submitted and completed | Drawable deadlines | Zero presentedTime | Missing callback |
| --- | ---: | ---: | ---: | ---: | ---: |
| Manual nextDrawable | 4 | 96 | 0 | 96 | 0 |
| CAMetalDisplayLink | 4 | 12 | 12 | 12 | 0 |

**Submission.** A process-local hook records each drawable ID, sequential acquisition, request, commit entry just before forwarding to Metal, return, completion and presented handler. Native time is Mach absolute time scaled to integer ns. Each acquisition brackets CACurrentMediaTime with Mach samples. Replay checks one native tick plus 2 ns for conversion, receipt identity, commit ordering, success status and reported [GPUEndTime](https://developer.apple.com/documentation/metal/mtlcommandbuffer/gpuendtime?language=objc) against the commit and completion callback. The GPU can finish before the callback runs.

**Deadlines.** The detached [CAMetalDisplayLink updates](https://developer.apple.com/documentation/quartzcore/cametaldisplaylink/update) supplied exactly three drawables per 650 ms observation. Each has its own targetTimestamp (render deadline) and targetPresentationTimestamp (prediction), separated here by about 16.667 ms. [targets.csv](../scripts/explorer/raw/reader-hardware/targets.csv) joins these by drawable ID within one process and one layer. One of twelve commits and six GPU ends came after the corresponding deadline. The most negative GPU slack was −101.623 ms on the first drawable. These are comparisons against the detached layer's target. They say nothing about dropped visible frames. No deadline is inferred for ordinary nextDrawable calls.

**Independent reference.** A CVDisplayLink on the main display reported 1,066 valid timestamp pairs across the eight processes. The median interval between its output predictions was 8.330417 ms across 1,058 within-process intervals. Median prediction lead over the callback witness was 10.821 ms. [refresh.csv](../scripts/explorer/raw/reader-hardware/refresh.csv) keeps both reference timestamps and the Mach witness. We used the deprecated API for bounded observation of host ticks without an AppKit window. Its predictions are independent of the Metal update's targets. There is no nearest-tick assignment, no fixed refresh assumption and no claim that a panel refreshed at this rate.

**Presentation.** All 108 measured handlers reported zero. Apple's [presentedTime](https://developer.apple.com/documentation/metal/mtldrawable/presentedtime) and the SDK's MTLDrawable.h describe zero for an unpresented or skipped drawable. A callback on its own cannot establish presentation. We retain zero, missing and positive separately. A positive native observation must match the drawable and lie between commit and handler. A positive detached result would invalidate this control. Even a valid positive report is an OS timestamp, with no measurement of line scanout or light emission.

**Repetition after the timing window.** The [repeat](../scripts/explorer/raw/reader-hardware/repeat-runs.csv) produced the same 108 completed submissions, all zero, with [zero late GPU ends among 12 deadlines](../scripts/explorer/raw/reader-hardware/repeat-targets.csv). In the first run, six were late. Load and process timing varied between rounds. This does not isolate the cause. Keep the rounds separate.

## Cross-checks and failed assumptions

- The manual pilot had 24 completed submissions. The first link pilot produced three updates but bypassed public nextDrawable, so its deadline rows have blank submission comparisons. The repeated control registers the actual update.drawable explicitly. Both pilot logs remain in [runs.csv](../scripts/explorer/raw/reader-hardware/runs.csv) and outside the eight-process totals.
- [guest.csv](../scripts/explorer/raw/reader-hardware/guest.csv) replays the complete Metal event lists of all 48 measured processes from [reader-submit](reader-submit.md) and the [two motion studies](reader-motion.md). GPUI had 702 acquisitions, 702 commits and 702 zero callbacks. Rune had 5,308 acquisitions, 5,304 commits, 5,300 zero callbacks and eight acquisitions without a callback. These counts cover the entire recorded windows. They require no reader to drawable join and include the previously documented missing reader record. No stream label fills a Metal field.
- The [first replay failure](../scripts/explorer/raw/reader-hardware/rebuild.log) exposed a bad assumption. GPUI's initial buffer used direct drawable present without a command-buffer presentDrawable request. The final [probe](../scripts/explorer/reader-hardware/Probe.m) associates a render target or resolve texture with the command buffer as in [frame-submit](frame-submit.md), checks conflicting IDs and intercepts direct present. It leaves framebuffer-only state and pixels untouched. The capture is specific to one layer and the two observed submission paths. Incomplete or ambiguous records fail verification. The probe can perturb timing.
- Per-process IDs establish buffer identity, without establishing which Luau state was displayed. The native launcher checks the real dense tree receipt separately. There is no input-to-image matching in this study. No evidence here justifies assigning the passive reference's deadline to either renderer.

- Both real binaries and all six fixture files matched [their expected hashes](../scripts/explorer/raw/reader-hardware/staged.sha256). We staged them without launching them. The [final windowless smoke check](../scripts/explorer/raw/reader-hardware/smoke-runs.csv) used the same launcher and native library. It linked all 24 direct submissions, all 24 command-buffer present requests and all three display-link updates. All 51 handlers returned zero. The visible branch and a genuine positive timestamp remain untested.
- The first [reproduction attempt](../scripts/explorer/raw/reader-hardware/repeat.log) compiled the current probe because the builder changed to its own source directory. Replay rejected the unexpected direct events. We kept those ten raw attempts and checked them separately with the newer parser. Copying the build script beside the archived sources fixed the working directory. Files named repeat-fixed-*.log produced the repeat CSVs. The first isolated Python one-liner for collecting repeats also omitted the module search path. The [failure](../scripts/explorer/raw/reader-hardware/collection-error.log) occurred before reading the logs. The standalone collector configures that path itself.

## Replay the evidence

Only Python 3.10+ with assertions and the two reader-hardware directories are needed for offline replay. The historical JSONL files are compressed copies verified against the original manifests. The command below rebuilds the tables from the logs in memory, with byte comparisons. Tests extract another isolated ZIP and exercise corrupted receipts, missing callbacks, invalid clock records, wrong drawable IDs and altered CSVs.

```sh
S=scripts/explorer/reader-hardware
R=scripts/explorer/raw/reader-hardware
(cd "$R" && shasum -a 256 -c SHA256SUMS)
python3 -IB "$S/report.py"
python3 -IB "$S/test_report.py" -v
```

## Collect on a dedicated physical Mac

Use macOS 14 or newer, a single display and an empty working directory. The original reader-submit hosts.tar has SHA-256 cc8d36746166f38b7758e8568733ff1d1998741951fdfbccd5dae3a8bcda8cab. To regenerate it, follow the [reader-display build](reader-display.md) and [reader-submit packaging](reader-submit.md) through prepare.py, stopping before any guest commands. Set PAYLOAD to the absolute hosts.tar path. The launcher only copies the two verified executables and six pinned fixture files. For intentionally rebuilt executables, pass --rebuilt-manifest with the trusted local payload.sha256. Only the two executable hashes can change.

```sh
S=scripts/explorer/reader-hardware
D=$(mktemp -d)
bash "$S/build.sh" "$D"
python3 -IB "$S/capture.py" "$PAYLOAD" "$D" "$D/staged"
python3 -IB "$S/capture.py" "$PAYLOAD" "$D" "$D/smoke" --smoke
```

The first Python invocation stages and checks both hosts in a private temporary tree without launching them. The second exercises the same loader and parser with the windowless Metal control. Run each command separately under the local 270-second limit. The capture uses the original development binaries with optimized core, no user profile and a private state directory. The hook loads in the test child only.

**Separate visible run, not executed in this study.** Only on a dedicated Mac where opening and potentially activating two test windows is explicitly allowed, leave the test display clear and run this command. It opens GPUI and Rune sequentially for four seconds each, with the production reader first. No input generation, screen capture, permission request or VM is involved.

```sh
python3 -IB "$S/capture.py" "$PAYLOAD" "$D" "$D/visible" --open-visible-windows-on-dedicated-mac
```

Inspect staged.sha256, gpui.views, rune.views, runs.csv and drawables.csv in the new visible directory. Require a valid 1,397-node, 96-action receipt on each host. Only positive presented_ns rows have a commit_to_present_us value. If the app closes early, the library fails to load or events are incomplete, keep the attempt and retry in another directory. Do not disable platform protections. Without an update tied to that drawable, deadline fields remain empty. A physical scanout claim would still require independent optical evidence.

### Repeating the historical controls

On a physical Mac the earlier windowless experiment can also be repeated without the fixture binaries. Run `bash scripts/explorer/reader-hardware/repeat.sh "$D/repeat"` with a fresh destination. It compiles the pilot and control source pairs archived under raw, runs the original two pilots and eight processes, and reconstructs their four tables. The initial hook's missing link events depend on how that OS supplies drawables. A failure to match those assumptions is a new result to retain separately.

[freeze.py](../scripts/explorer/reader-hardware/freeze.py) staged the original compressed inputs, source snapshots and logs. [collect.py](../scripts/explorer/reader-hardware/collect.py) added the later smoke and stage checks. To reproduce the full collection in one pass after recording, use `freeze.py WORK RAW`, `collect.py WORK RAW WORK/smoke`, `report.py --directory RAW --write`, then `freeze.py seal RAW`. Use an empty RAW for future evidence. WORK for collection includes the historical preparation logs, failed replay and diagnostics, separate source versions and both build logs. The sealed replay uses none of the working directory.
