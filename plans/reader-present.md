# Which Luau state reached a Metal drawable?

The [earlier native control](reader-hardware.md) linked submissions and presentation callbacks without identifying the state inside the buffer. This experiment adds a code rendered by Luau inside the same 96-conversation component. The observer reads only that code from the test app's own output texture. It never reads the desktop or sends input.

## What reached the drawable

**All 96 states linked in four fresh GPUI/Rune pairs, including 88 programmatic changes. None of the 732 identified drawables reported a positive presentation time.** The coordinator ran the validation in a dedicated VirtualMac2,1 guest, macOS 27.2 (26B123). Both sessions restored the guest and released it. I worked from the returned traces. The retry pilot linked another 24 states in two processes. It is excluded below.

| Warm interval, median [min, max] in ms | GPUI | Rune |
| --- | ---: | ---: |
| Checked read end to first coded commit | 20.922 [8.329, 43.919] | 5.394 [4.848, 17.842] |
| Luau view entry to first coded commit | 29.057 [12.148, 57.267] | 8.868 [8.004, 22.016] |
| View entry to reported presentation | unavailable | unavailable |

For the [32 matched warm states](../scripts/explorer/raw/reader-present/pairs.csv), the [per-launch median differences](../scripts/explorer/raw/reader-present/summary.csv) from checked read end to first coded commit were −14.783, −15.641, −18.750 and −11.993 ms (Rune minus GPUI). Their median was −15.212 ms. These intervals include application scheduling, renderer work and the blit probe. The result describes submission in this guest only. There are zero usable same-state presentation pairs and no basis for ranking visible latency.

The [per-state rows](../scripts/explorer/raw/reader-present/samples.csv) retain all copies. Among the 32 warm states per renderer GPUI submitted 32 coded buffers and Rune submitted 429. Across all 48 states per renderer, including startup and settling, those counts were 53 and 679. Every [buffer](../scripts/explorer/raw/reader-present/buffers.csv) had a matching ID and a zero callback in the paired block. Repeated submissions for a single state do not imply repeated appearances on the panel.

## Boundaries

A physical Mac with a display reserved for this test was unavailable. The user's desktop stayed untouched. The [windowless control](../scripts/explorer/raw/reader-present/detached.csv) submitted 24 real Metal frames on the Mac. Twelve used direct drawable present and twelve used command-buffer present. All 24 codes decoded, all command buffers completed and all 24 handlers reported zero. No synthetic presentation values enter the analysis.

The [historical control](../scripts/explorer/raw/reader-present/historical.csv) independently replays 216 actual GPUI and Rune state changes in the first four [reader-submit](reader-submit.md) rounds. It verifies the older same-image acquisition codes, Luau state and command-buffer identity and preserves all reported zeros. This is independent of the new blit. No ScreenCaptureKit display label or predicted refresh timestamp fills a presentation field.

## Protocol

1. [Stage](../scripts/explorer/reader-present/prepare.py) the two existing instrumented development hosts, exact stylesheet, shell and three shipped components. The launcher switches only the private mod and adds a [process provider](../scripts/explorer/reader-present/pulse.py). It starts each app with a fresh state directory, no user profile and no action or edit permissions. A single disposable test window owns one Metal layer.
2. The provider emits step 1 after a requested 850 ms, then steps 2–11 at requested 220 ms intervals. The [mod](../scripts/explorer/reader-present/inbox.luau) accepts only the next step. It alternates the selected conversation between rows 1 and 2. There is no automatic replay of a missing change. The provider exits on stdin closure. The runner waits for 13 checked receipts, bounded by eight seconds, then leaves 750 ms for callbacks. It checks the diagnostic log every 50 ms from a separate process. Collection never waits for a positive presentation timestamp.
3. Replacing the old marker's text with twelve equal-width cells adds eleven nodes. The code uses blue and red guards, five little-endian bits and their complements in magenta and green. The low bit comes from the selected ID, the higher bits from the ordinal. Each state is unique within the process. The instrumented Rust traversal checks action IDs in order and agreement of selected state with the typed tree. Replay requires one shell receipt and twelve dense views, each with 1,408 nodes, 96 actions, zero errors and the expected arm, ordinal and selection.
4. The [hook](../scripts/explorer/raw/reader-present/Probe.m) associates each acquired drawable with a process-local sequence and its Metal drawableID. It follows the render target, resolve texture and presentation request to the command buffer. GPUI can present the first drawable directly. A [blit](../scripts/explorer/reader-present/Read.m) in that same command buffer samples the central column of each cell in the first 256 texture rows, before forwarding commit. Only compact classified color words, location and counts leave the app. The decoder requires guards, opposite bit pairs and at least three matching scan positions with vertical witnesses eight pixels above and below. An ambiguous word fails.
5. [Replay](../scripts/explorer/reader-present/receipts.py) checks event uniqueness, callback identity, clock brackets, status and the ordered sequence of decoded changes. Each state's first coded buffer must commit after the checked read and before the next view starts. Further copies retain their own receipts. A final acquisition interrupted at shutdown can remain incomplete. It contributes no inferred state. This handles extra Rune submissions without choosing the nearest commit.
6. Raw view times are Mach ticks, converted using the child's logged timebase to the same integer ns as the Metal hook. CACurrentMediaTime must fall inside its sampled Mach bounds with one tick and 2 ns conversion allowance. The read-to-commit interval starts when the checked tree is complete and ends immediately before the underlying Metal call. It includes scheduling and probe work. The observable state boundary is entry to the Luau view that produced that tree. The test does not time provider emission or dispatch.

[Metal's presentedTime](https://developer.apple.com/documentation/metal/mtldrawable/presentedtime) is usable only on the identified drawable with a positive timestamp between the forwarded commit and the handler witness. The same drawable must have a successful command-buffer completion. A missing callback stays blank and zero stays zero. A later positive copy, if one exists, has separate first_positive fields. The primary view_present_us always follows the first coded buffer. The data do not establish scanout or a refresh deadline.

The probe disables framebuffer-only mode and requests a 786,432-byte shared buffer per acquisition, including row padding. It also emits diagnostic events. Buffer copies, logging and the larger marker can affect timing. This is an instrumented development workload. Do not compare these durations with an uninstrumented release build.

## Pairing

One GPUI/Rune pilot precedes four fresh launch pairs. GPUI leads rounds 1 and 4, Rune leads 2 and 3. First-reader order alternates ABAB in each host, with A the older reader and B the production traversal. Each launch runs ABBABAAB or its complement cyclically. Drop the initial state and first three changes from the warm comparison only. Match draws 4–11 across hosts by launch, arm, ordinal and selection. The signed difference is Rune minus GPUI, in microseconds. The per-launch presentation median requires eight valid pairs. Aggregate across launches, keeping these four independent rounds distinct from the 32 correlated within-round observations.

## Validation notes

The [first headless check](../scripts/explorer/raw/reader-present/hosts.log) reached an assertion in the older measurement binary. Both instrumented binaries failed in their checking mode. [An unchanged copy](../scripts/explorer/raw/reader-present/preflight.log) reproduced it with the original fixture, which rules out the new barcode as a necessary cause. We retained the failure. The ordinary Moonframe checker [loaded the staged app](../scripts/explorer/raw/reader-present/restage.log), including its provider. This alone cannot validate a rendered state. Taplo reordered the provider manifest before deployment. Both manifests are retained and the blit source was byte-identical. The [provider pipe check](../scripts/explorer/raw/reader-present/provider.log) exercised the full sequence and an early stdin closure.

## Incomplete first pilot

The coordinator ran the visible validation in an isolated macOS guest. The first launcher slept for 4.35 seconds after starting each process. GPUI recorded all twelve states. Rune recorded eleven, ending 3.265 seconds after the probe clock started, about 16 ms before the next update was expected at the observed cadence. This is consistent with startup consuming the fixed wait. The [initial states](../scripts/explorer/raw/reader-present/initial-states.csv) preserve all 23 identified observations. [Pilot coverage](../scripts/explorer/raw/reader-present/first-pilot.csv) shows their actual time range. The paired block did not start. The retry changed the external collection lifetime only. Replay compares the two staged manifests and leaves this first attempt out of every summary.

## Offline checks

With Python 3.10+ and assertions enabled, these commands work from the checkout or an extracted kit containing just the two reader-present folders. They verify input digests, reconstruct CSV bytes and test an isolated ZIP and real corrupted receipts.

```sh
S=scripts/explorer/reader-present
R=scripts/explorer/raw/reader-present
(cd "$R" && shasum -a 256 -c SHA256SUMS)
python3 -IB "$S/report.py"
python3 -IB "$S/test_report.py" -v
```

The coordinator used [validation.py](../scripts/explorer/reader-present/validation.py) with separate scratch directories for each guest attempt. Its explicit guest mode is solely a control and rejects a nonzero timestamp in replay. The recorded guest harness uses the previous reader-submit lifecycle and shared private transfer. The first pilot and retry are identified by first-guest-* and guest-* logs respectively. The archived payload manifest, generation sources, probe, launch script hashes and raw JSONL let the offline checks work without a machine lease or the 212 MB binary archive. The script manifest covers every file in the reader-present source directory. Keep all of them in extracted kits.

## New measurements

Use macOS 14 or newer on a dedicated machine with one test display and command-line developer tools installed. Set PAYLOAD to the absolute reader-submit hosts.tar path. Its original SHA-256 is cc8d36746166f38b7758e8568733ff1d1998741951fdfbccd5dae3a8bcda8cab. The [build path](reader-hardware.md#collect-on-a-dedicated-physical-mac) describes regeneration. With trusted locally rebuilt executables, add --rebuilt followed by the local payload.sha256 to prepare.py. Only executable digests can vary. The generated package includes a disposable process provider and the synthetic fixture. Never load the probe into a personal application.

```sh
S=scripts/explorer/reader-present
D=$(mktemp -d)
python3 -IB "$S/prepare.py" "$D" "$PAYLOAD"
bash "$D/package/build.sh"
bash "$S/detached.sh" "$D"
python3 -IB "$S/check_provider.py" "$D"
```

Only after reserving the display and explicitly allowing visible test windows, use the following commands. They may activate those windows. The runner neither operates the host UI nor requests screen recording. Keep the test windows uncovered. Check the pilot before running the four launch pairs. Each output is exclusive. Use another directory for a retry.

```sh
python3 -IB "$D/package/run.py" --help
(cd "$D/package" && python3 -IB run.py pilot --dedicated-visible-mac)
python3 -IB "$S/report.py" --capture "$D/package" --pilot-only
(cd "$D/package" && python3 -IB run.py paired --dedicated-visible-mac)
python3 -IB "$S/report.py" --capture "$D/package" --write
```

Preserve manifest, compiled, pilot.jsonl, paired.jsonl and the generated CSVs. Inspect samples.csv for missing and zero values, buffers.csv for duplicates and pairs.csv for paired availability before using summary.csv. A complete validation can still yield no usable presentation intervals.
