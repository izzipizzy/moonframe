# Rune and GPUI benchmark archive

14–16 December 2026 · Moonframe framework experiments

Start with [comparison data](../scripts/explorer/tables/comparisons.csv) for charts,
[the evidence manifest](../scripts/explorer/tables/evidence.sha256) for file
integrity and [the measurement kit](../scripts/explorer/README.md) for the
commands. The [framework review](framework-progress.md) explains why these
workloads matter. The experiments exercise the same Luau framework through
both rendering backends. Each study has its own builds and timing boundaries.

## Which result belongs in which post?

### 1. How a virtual list asked for 240,000 points of rows

[Folder experiment](interaction-postmortem.md) · [All stages](interaction-measurements.md) ·
[Control patches](../scripts/explorer/controls/) · [Build hashes](../scripts/explorer/raw/builds.sha256)

Open a folder of 10,000 empty files. Stop at the first changed child-name region
on the guest screen. Each number below is a warm median in milliseconds.
Keep each row in a separate panel. The two-window runs also check that the
other window stays collapsed.

| Campaign | GPUI | Rune | Warm openings per host |
| --- | ---: | ---: | ---: |
| [First Finder reference](../scripts/explorer/expansion-ms.csv) | 79.155 | 116.400 | 20 |
| [Viewport and dispatch fixes](../scripts/explorer/raw/visible.csv) | 92.240 | 106.155 | 20 |
| [Worker replacement, after](window-attribution.md) | 63.896 | 42.271 | 10 |
| [Native timing, after](host-latency.md) | 78.069 | 58.151 | 10 |
| [Reader, after](reader-cost.md#what-reached-a-screen) | 64.4935 | 50.0305 | 10 |

Finder's 79.805 ms belongs only with the first row. Finder drew different
metadata and icons. No Finder run accompanied the fixes. In the second
campaign Rune went from 123.800 to 106.155 ms, but its p95 went from 125.450
to 127.800 ms. Show both tails and reverse run orders. For the last three
rows use the [matched openings](inspection-latency.md). The reader result
has a 13.3725 ms median paired GPUI minus Rune gap. Subtracting unpaired
medians gives a different number.

### 2. What does a fast click look like?

[First pixel](first-pixel.md) · [Traces](../scripts/explorer/raw/live/first-pixel.jsonl) ·
[Matched statistics](../scripts/explorer/raw/live/first-pixel.csv) ·
[Experimental patch](../scripts/explorer/presentation/color-motion.patch)

Click a selection in a 10,000-row virtual list. Four launches and eight clicks
per arm gave 128 transitions. Exclude the first click of each launch for
the 28 observations per arm below. Values are median / nearest-rank p95,
in ms, from posting a click to the guest compositor sample.

| Release build | First changed pixel | Target color threshold |
| --- | ---: | ---: |
| GPUI | 40.921 / 53.061 | 40.921 / 53.061 |
| Rune | 28.288 / 47.011 | 187.814 / 261.778 |
| Rune control, spring on | 28.942 / 39.280 | 187.665 / 222.614 |
| Same binary, spring off | 29.225 / 40.506 | 29.225 / 40.506 |

Show first change and threshold on the same time axis. Rune changed first
in 26 of 28 stock pairs. Only the last two rows isolate the animation.
Turning off the spring advanced the threshold by a paired median 155.3095 ms
and shifted first response by +0.0305 ms. Production settings stayed unchanged.
The threshold is an RGB gate. The capture can miss intermediate frames.
[Physical display clocks](physical-display.md) measured available refresh
cadence separately. Physical input-to-photon time remains unmeasured.

### 3. How much does inspection cost?

[Startup and idle](presentation-study.md) · [Active traces](../scripts/explorer/raw/live/first-pixel-active.jsonl) ·
[Component capture](live-capture.md#measurements) · [Editor](source-files.md)

Keep granting access, actively querying, capturing and replaying separate.

- In the [grant study](../scripts/explorer/raw/live/presentation-release.csv),
  16 launches and 96 clicks measured startup, idle wakeups and target
  color. Warm paired threshold changes were −0.3025 ms on GPUI and
  −0.1395 ms on Rune. No queries ran during these clicks.
- In the [active study](first-pixel.md#active-explanations-during-clicks),
  64 clicks included 32 with three explanations each. All 96 agreed with
  their queries. Warm first-change differences were +1.3255 ms on GPUI
  and −3.793 ms on Rune. Both directions occurred in 14 pairs per host.
  Two launches per condition cannot establish negligible overhead.
- For a selected file, capture fell from 3,750.042 to 45.750 µs in GPUI
  and 3,830.458 to 47.750 µs in Rune between the original repeat and
  final picker build. These are nearest-rank p50 values over 30 direct
  calls per host in unoptimized builds. The timer excludes picker input.
  [First recordings](capture-hosts.md) and [later samples](../scripts/explorer/raw/live/capture-hosts.csv)
  retain replay, idle time and slow observations.

### 4. Where did Save spend its time?

[Stage study](incremental-reload.md) · [GPUI samples](../scripts/explorer/tables/incremental-gpui.csv) ·
[Rune samples](../scripts/explorer/tables/incremental-rune.csv) · [Binary identifiers](../scripts/explorer/raw/live/reload-builds.sha256)

Draw three before-and-after charts with separate clocks. Each pair below
uses a shell-only edit and reports median milliseconds.

| Clock | Full | Incremental | Observations per arm |
| --- | ---: | ---: | ---: |
| Release core, read through settle | 65.521 | 0.233 | 16 |
| [GPUI](incremental-gpui.md), shortcut to inspector observation | 400.937 | 226.616 | 8 |
| [Rune](incremental-rune.md), shortcut to changed frame | 201.051 | 15.949 | 16 |

Core reused the catalogue and rules that consumed a median 90.55% of full
reload time. Its roughly 281× ratio excludes the window. GPUI and Rune are
unoptimized headless tests with different schedulers and endpoints. GPUI
retains a 120 ms debounce, often over 200 ms under its test scheduler.
Rune's slowest incremental Save took 152.484 ms. Neither host's result
measures a displayed pixel. Mixed changes and manual reloads still take
the full path. The [15 conflict trials](review-session.md#follow-the-receipt-to-the-tree)
show why a write receipt alone cannot establish which version appeared.

The [single-mod experiment](module-reload.md) has two independent
release recordings. Each kept 16 pairs after four warmups. The first
medians were 121.076 ms full and 1.296 ms incremental. On repeat they
were 98.488 and 1.020 ms. Chart `module-reload` by run and retain the
order in [run one](../scripts/explorer/raw/live/module-reload-inbox-v1.csv)
and [run two](../scripts/explorer/raw/live/module-reload-inbox-repeat-v1.csv).
These are shared core costs. The subsequent [guarded loader](module-watch-core.md)
has its own [release recording](../scripts/explorer/raw/live/module-reload-inbox-guarded-v1.csv).
Its medians were 85.347 ms full and 0.793 ms incremental in the same run.

The [native watcher comparison](module-watch-native.md) uses the same
authored Files edit and fixed debug binaries. Select `module-watch` in
the [chart data](../scripts/explorer/tables/comparisons.csv) or use
[all 32 operations](../scripts/explorer/tables/module-watch.csv).
Keep native apply and undo separate. Event to start dominated the
incremental GPUI timing. The shorter Rune interval includes a manual
frame advance immediately after wake. See the study before charting.

### 5. Can an agent explain a highlight and verify a change?

For the [selection experiment](selection-reasons.md) chart update, query
and explanation separately. Each `selection` series has 64 warm samples
in the shared core. The [source](../scripts/explorer/raw/live/selection-costs.csv)
preserves run order. The [24 native observations](../scripts/explorer/raw/live/files-revisions.csv)
are a separate correctness trace. On 241 → 239 both hosts retained the
prior Files revision at first. GPUI reported 239 points, Rune 240.90625.
See [what each host sampled](live-width.md#which-files-draw-did-we-inspect)
before comparing them.

The [known-width follow-up](width-first-draw.md) keeps the measured
path as a control. Separate first draw from two forced draws. Attribute
the difference to the mount contract and layout on that host.

The [reviewed hint](review-frames.md) checks which version reached each
native host after a real write. Its [eight cases](../scripts/explorer/tables/review-frames.csv)
include two denials, with no associated reload. The [verification rerun](../scripts/explorer/raw/live/review-frames-repeat.log)
preserves all eight host records separately, including geometry. The
[scripted Files change](../scripts/explorer/raw/live/files-edit-selection.json)
exercised the selection declarations through apply and undo.

The [Files authoring controls](authoring-trials.md)
time a predefined change. Each of the 32 pairs in [the recording](../scripts/explorer/raw/authoring/files-size-v1.json)
contains both programs. The `files-controls` rows compare reload and the sum
of seven width sends. Subtract ordinary from declarative within each pair.

The separate [independent pair](files-attempts.md) submitted two different
programs. The [native follow-up](files-native-review.md) records 108
observations across eight apply and undo cycles. Use the two runs per
host as traces. Their endpoints differ and the author sample is one per
arm. The archive preserves these records outside the distribution table.

The [second author pair](inbox-attempts.md) edited one shared program.
Their [native traces](inbox-native-review.md) include each host's first
and settled frames. Both panes retained their own selection. Undo showed
the newer input. Rune's animated element bounds temporarily excluded
some glyph centers that the actual clips still included. Keep these
[GPUI](../scripts/explorer/raw/live/inbox-native-gpui-v1.log) and
[Rune](../scripts/explorer/raw/live/inbox-native-rune-v1.log) traces
separate from screen captures.

[Shared component discovery](component-discovery.md) adds 160 release
batches of 32 lookups. Chart `component-discovery` by total mods and
number of consumers. Each point in the distribution is a batch average.
The combined [GPUI](../scripts/explorer/raw/live/scope-gpui-v1.log) and
[Rune](../scripts/explorer/raw/live/scope-rune-v1.log) logs preserve
Inbox apply and undo with discovery and the Files resize and reload
checks. Keep these correctness runs separate from timing campaigns.

### 6. Did the first draw reflect the requested width?

Two combined test runs repeated Files and Inbox review on each native
host. Keep the [first GPUI](../scripts/explorer/raw/live/joined-integrated-gpui-v1.log)
and [first Rune](../scripts/explorer/raw/live/joined-integrated-rune-v1.log)
logs as development observations. The final
[GPUI](../scripts/explorer/raw/live/joined-final-gpui-v1.log) and
[Rune](../scripts/explorer/raw/live/joined-final-rune-v1.log) logs also
record icon positions. All four retain the native test output for review
timings, row revisions and bounds. These were debug runs on a shared
machine. Do not pool them with the focused trials.

Read the two `files-frame` sequences in each final log in order. The
first uses the declared width and the second uses measurement. Starting
at 241 points, the sequence requests 239, 240, 241, 239 and 241.
Across both hosts the declared path matched the requested threshold
on **10 of 10** first draws. The measured path matched on **2 of 10**,
the two 240 to 241 transitions that stayed above the threshold.
Both paths matched on all settled draws. On Rune the first 239 to 240
transition still reported a moving rectangle 239.04688 points wide.
The decision uses the target allocation, while the rectangle reports
the current animation. These observations concern the requested width.

The [layout decision study](width-band.md) passes the visibility
decision instead of every pixel of width. Chart `width-band` by
interval. The 1,200 [raw samples](../scripts/explorer/raw/live/width-band-samples.csv)
include first draw, two draws and views run. At 240 ↔ 241 the new
boolean avoids one view per resize. On crossings both views run.

### 7. What did public commands cost?

The [command palette](framework-progress.md#command-palette-results) exposed a
keyboard discrepancy in the Rune adapter. The two native tests per host
check behavior. Keep them separate from these headless debug measurements.

* [Projection](seven-1.md) compares on-demand hierarchy with catalog lookup
  for 16, 128 and 512 built rows. The [raw pairs](../scripts/explorer/raw/live/seven-1-projection.txt)
  include both costs.
* [Explanation](seven-3.md) separates the row query from normal updates.
  The [filter study](seven-6.md) measured a median increase of 54 µs for
  “toggle” and 40 µs for clearing it. The machine was shared with builds.
* [Replay](seven-4.md) tests equivalence after process exit. The
  [maintenance study](seven-7.md#independent-submissions) records both
  initial submissions separately from the alternating reload controls.

### 8. Which command did the user pick?

The [combined study](framework-progress.md#from-a-click-to-a-reviewed-change)
uses real inspector hit testing, plus separate tests of the same two
authored source changes on both backends.

* The [protocol recording](../scripts/explorer/raw/live/pick-protocol.jsonl)
  has a row per request and reply. Group by host, case and method. Within a
  case check every revision against the original ready status before
  comparing results across hosts without revision strings. The two
  mechanisms for detecting unwanted redraws differ. GPUI counts inspector
  frames. Rune checks the wake callback result and commit count.
* [Source evidence](pick-3.md) includes [raw query costs](../scripts/explorer/raw/live/pick-3-rows.csv).
  These measure core explanation work separately from transport and layout.
* [GPUI](pick-2.md) recorded [watcher stages and paint observations](../scripts/explorer/raw/live/pick-2-gpui.txt).
  [Rune](pick-6.md) recorded [animated geometry and glyph centers](../scripts/explorer/raw/live/pick-6-rune.csv).
  Both tests checked first and settled content, keyboard focus and parent
  receipts. Only GPUI recorded wall-clock stages. A Rune commit count
  cannot be compared with a GPUI paint timestamp. Neither test observed
  physical display presentation.

Run from the checkout root. Preserve stderr as well as stdout. Each
`pick-record ` prefix precedes a JSON object, sometimes after the test name.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe --lib --no-default-features \
  --features markdown,alacritty,docs,messaging,studio command_palette:: -- --test-threads=1 --nocapture
cargo test --locked -p moonframe-rune --lib command_palette:: -- --test-threads=1 --nocapture
```

### 9. What does inspection add while typing?

The [integrated session](framework-progress.md#one-session-from-a-click-through-undo)
connects a pointer hit, a scoped proposal, private host approval and fresh
undo. The [protocol](../scripts/explorer/raw/live/journey-protocol.jsonl)
contains ten requests and replies per host. The [GPUI accessibility result](journey-2.md)
and [Rune first-frame pick](journey-6.md) measure separate host behaviors.

For the [typing experiment](journey-7.md), plot each renderer separately.
Use the `palette-inspection` rows in comparisons.csv. Each condition has
240 measured keystrokes in 12 windows after excluding two warmup pairs.
Times below are median / nearest-rank p95 in ms. The paired column uses
the median of individual differences matched by pair, cycle and key.

| Debug timing boundary | Off | Picking | Paired change |
| --- | ---: | ---: | ---: |
| [GPUI to paint callback](../scripts/explorer/raw/live/journey-7-gpui.csv) | 1.633 / 5.301 | 1.860 / 5.335 | +0.180 |
| [Rune to frame return](../scripts/explorer/raw/live/journey-7-rune.csv) | 1.752 / 2.300 | 1.895 / 2.317 | +0.108 |

Both modes ran zero Luau views during the no-input periods. GPUI still
painted twice per simulated second. Rune committed once in the [first
second](../scripts/explorer/raw/live/journey-7-tail.csv) and zero times in
the second. The two clocks stop at different stages, before presentation.
Neither benchmark sends requests while typing. Keep the pilots separate.

### 10. What happens when a provider stalls?

[Method and controls](desktop-responsiveness.md) · [Full statistics](../scripts/explorer/desktop/summary.csv) · [Release traces](../scripts/explorer/raw/desktop/)

Use the `desktop-provider` rows. With inspection traffic and an outstanding
provider request, the following are guest compositor times in ms, median /
nearest-rank p95. Each cell contains 32 warm clicks in four launches.

| Host | First change | Within 20 RGB levels through the last sample |
| --- | ---: | ---: |
| GPUI | 41.121 / 53.058 | 41.121 / 53.058 |
| Rune | 31.923 / 43.125 | 352.991 / 373.945 |

All 16 blocked launches responded before release and acknowledged the
eventual completion. Of 432 query/explain pairs, five returned stale.
The `traffic_*` rows subtract quiet from active and `stall_*` subtract
done from blocked for the same host, block and click. Keep first clicks
and six fresh-process minimal launches per host separate. The `complete`
metric counts captured samples during idle. App frame counts and physical
scanout remain unknown. Raw CPU deltas have unspecified units and stay
outside the chart table.

The [second-window study](desktop-peer.md) puts the provider in a peer
window in the same process. Use `desktop-peer` rows and the
[48 individual clicks](../scripts/explorer/tables/desktop-peer.csv).
Keep this separate from the single-window campaign. Drop the first click
per launch and pair blocked and done by block, host and click index.
Median first change during a stall was 56.838 ms for GPUI and 31.7085 ms
for Rune. The GPUI control includes a 390.110 ms outlier. Two launches
per condition cannot establish a reliable tail or a speedup.

The [reveal check](desktop-reveal.md) used a fresh four-launch block
and 24 clicks. Both hosts showed completion when the observer raised
the covered window. The observer took its first sample over 250 ms
after confirming window order. Keep those observations separate from
the latency distributions.

### 11. What can a client verify after an edit?

The [outcome records](review-outcomes.md) distinguish writing the file,
loading the expected revision and host observation of a draw. The original
ten-step recording above stopped at queueing. Keep these new traces separate.
For a changed peer during review, the [GPUI](../scripts/explorer/raw/live/inbox-peer-gpui-v1.txt)
and [Rune](../scripts/explorer/raw/live/inbox-peer-rune-v1.txt) recordings
pair each rejection with fresh review and watcher results. They use the
debug fixtures and host-specific timing boundaries from the [Inbox study](inbox-native-review.md).

For [tabs](tab-actions.md), `private-tabs` measures 32 alternating pairs
of ordinary private redraws. The [two independent submissions](framework-progress.md#independent-tab-submissions)
measure a different question about maintaining an explicitly public action.
Both authors added 84 bytes. Do not infer a speed advantage from one pair.

The [Rune shortcut benchmark](tab-actions.md#rune-key-routing-and-repaint-cost)
uses `stack-keys` rows. The paired median cost of handling a key through
a simulated frame rose by 1.85 µs and forced tab repaint by 4.69 µs.
These debug measurements compare two working routes on Rune. They do
not compare renderers or include display presentation.

### 12. Where does launch time go?

The [native study](native-acceptance.md) uses six release launches per
build, alternating all six orders in one Mac guest. In `native-launch`,
`total` measures launch request to the first observed marker and
`to_build` stops at the first element build. GPUI medians were 430.36
and 320.94 ms, Rune 532.76 and 459.01 ms, and Rune with the accessibility
fix 521.78 and 463.31 ms. Six observations make nearest-rank p95 equal to
the maximum. The fixture contains no button. These figures cannot measure
the cost of the disabled button fix. The same study retains accessibility
activation, press receipts, composition and wait controls separately.

### 13. What did better explanations buy?

[Guard inputs](explain-inputs.md) retain both the first implementation
(`guard-pilot`) and the revised lookup (`guard-cost`). For a draw of 24
opted-in controls the paired median added cost was 264 µs in the pilot
and 61 µs in the follow-up. Concurrent builds slowed the pilot baseline.
The difference cannot isolate the lookup change.
The [six Luau pairs](owner-trials.md) expose the benefit of a declared
reason even without access to private state. The `owner-reload` rows
record debug workspace reloads. Both studies exercise shared code.
Keep these separate from renderer timings. The [new client](owner-trials.md#could-a-new-client-undo-the-change)
also left its failed first undo and successful retry in the archive.
The [job card journeys](authorized-edits.md) show what each host observed.

## More evidence for the postmortem

| Topic | Studies and controls |
| --- | --- |
| Design, early provider and Finder history | [Original plan and local summaries](semantic-runtime.md#local-measurements), [progress](framework-progress.md), [upstream proposals](../scripts/explorer/upstream/README.md) |
| Two inboxes and stale results | [Replay](two-inbox-replay.md), [stage counters](inbox-stages.md), [attribution](native-inbox-attribution.md), [filter race](revision-replay.md) |
| Luau conversion, allocation and reuse | [View cost](view-cost.md), [reader](reader-measurements.md), [checked rows](checked-measurements.md), [transfer](transfer-measurements.md) |
| Native work and pane visibility | [Frame breakdown](frame-work.md), [panes](pane-measurements.md), [viewport](current-bounds.md), [cache validity](incremental-validity.md) |
| Motion, scrolling and idle | [Joint study](motion-and-scroll.md), [identity](transition-identity.md), [Rune idle](rune-idle.md), [GPUI safety](gpui-safe.md), [width thresholds](live-width-next.md) |
| Live edits and recovery | [Worker handoff](window-worker.md), [large owner](window-large.md), [indexed rows](window-indexed.md), [recovery](window-recovery.md), [reviewed writes](patch-commit.md) |
| Editor measurements | [GPUI](save-gpui.md), [Rune](save-rune.md), [first GPUI reload](reload-gpui.md), [first Rune reload](reload-rune.md) |

## Data dictionary and provenance

Each row of `tables/comparisons.csv` identifies study, scope, host,
condition, metric, unit, center method, sample count, minimum, center,
p95, maximum and the source path relative to the repo root. These are
chart inputs for common questions. The manifest also covers samples,
fixtures, control logs and full reports outside those questions. Some
early measurements, including the Bash comparison, survive as summaries
in the notes only. Never expand a median into imaginary samples.

- `guest` includes scheduling and screen observation. Compare only like
  workloads, endpoints and conditions within a campaign. In the grant
  study, `first` means first **click** to threshold. In the pixel study,
  `warm_first` means first **change** on subsequent clicks.
- `within-host` identifies different native fixtures or timing boundaries.
  `headless` capture uses the same selected-file workload without display.
  `core` excludes both hosts. Times retain the stated unit, except that
  the comparison table converts the GPUI editor key interval to ns.
  Divide ns by 1,000,000 and µs by 1,000 for ms. Wake counters are counts.
- `minus` names specify the signed order. Pair before summarizing. P95 uses
  nearest rank and equals the maximum with ten observations. Launches
  cluster clicks. Sample counts do not imply independent processes.
- Raw Save tables include the original warmups where available.
  `verified-gpui` measures file verification. `save-*` measures the dirty
  editor. `incremental-*` measures reload. Retain the initial GPUI pairs
  separately from final pairs. The build hashes label the headless
  snapshots plus the separate release guest controls. The worktree
  changed during development. A checkout at the parent commit alone
  cannot recreate those binaries.
- In [live records](../scripts/explorer/raw/live/), `shell-reload-pilot`
  predates shared revisions. `rune-distribution` passed 23/50 times,
  `rune-stress` passed 50/50. Both fixture setup and code changed.
  Harness seconds are rounded test durations, unsuitable for frame timing.
  `windows-complete`, `windows-control-final`, `latency-early` and
  `latency-split` are intermediate joins of existing runs. Count each
  underlying click once. Recovered `latency-legacy` and `explorer-checkout`
  lack complete build provenance and stay outside headline comparisons.

## Rebuild and retain

From the repository root, or an extracted archive with Python 3.11+,
run the following offline checks. The analysis uses the standard library.

```sh
python3 -B scripts/explorer/benchmark_archive.py
python3 -B scripts/explorer/report.py | cmp - plans/interaction-measurements.md
```

To add a study, use a new filename and record hardware, OS, display scale,
build flags and hashes, workload, cold/warm rule, order, timing boundaries,
failed runs and outliers. Keep identifying paths and real application data
out of the kit. Update the relevant analysis and run the following commands.

```sh
python3 -B scripts/explorer/benchmark_archive.py --write
python3 -B scripts/explorer/benchmark_archive.py --bundle moonframe-benchmarks.zip
```

The writer refuses to replace previously recorded evidence. The ZIP
contains the measurement kit, study notes, derived tables and `SHA256SUMS`.
It excludes application binaries and the full source checkout. An extracted
copy supports offline analysis. Rebuilding the apps or following source
links needs the corresponding repository. Review the notes and traces
for publication before sharing the archive externally.
