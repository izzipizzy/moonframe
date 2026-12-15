# How a 600-point window asked for 240,000 points of rows

Moonframe engineering journal, December 14, 2026

**A virtual list can have perfectly lazy data and still build a thousand rows for one click.** The list was doing what its renderer asked. Finding the reason took three views of the same interaction, from inside the workspace, inside each native host, and outside the application.

The two fixes brought median click-to-visible time on Rune from **123.8 to 106.2 ms** in our macOS VM. The improvement held in both run orders. The slow end of the distribution remains unresolved. In a second application of the same primitives, publishing an inbox of 100,000 conversations fetched 64 rows and took a median 2.82 ms in the release workspace.

The product question is whether a person or agent can discover a control, act on it, explain the work that followed and safely repeat an experiment. Explorer gives us a workload with real input, asynchronous data, changing identity and two hosts. A conversation list gives us a way to catch assumptions specific to files. The [original design record](semantic-runtime.md) covers the original comparisons, earlier Bash experiments and the seven recommendations.

## What we measured

Click the disclosure triangle on a collapsed folder of 10,000 empty files. Stop when the first few names become visible. A press starts a monotonic timer. The [probe](../scripts/explorer/visible.swift) uses the presentation timestamp of the first complete ScreenCaptureKit frame whose previously blank text region changes enough. It checks for a blank region again after every collapse. This measures a visible change. It cannot establish that all rows are interactive.

The earlier [Finder run](../scripts/explorer/expansion-ms.csv) gave us a reason to investigate. Warm medians were Finder 79.805 ms, GPUI 79.155 ms and Rune 116.400 ms. Finder's two batches differed by over 24 ms. It also displayed more metadata and icons. We kept those observations separate from today's intervention. We did not rerun Finder in the second campaign.

### The comparison that tests the fixes

The [second campaign](../scripts/explorer/raw/visible.csv) ran with interaction tracing disabled. Each batch opened a fresh process, discarded expansion zero and kept ten. Batch A ran original Rune, fixed Rune and stock GPUI. Batch B reversed the order. All three acted on the same folder. Values are milliseconds.

| Build | A median | B median | Pooled median | Pooled p95 |
| --- | ---: | ---: | ---: | ---: |
| Rune before | 124.14 | 123.45 | 123.80 | 125.45 |
| Rune with both fixes | 106.16 | 104.85 | 106.16 | 127.80 |
| GPUI reference | 72.40 | 104.54 | 92.24 | 118.10 |

The pooled Rune median fell 17.645 ms, about 14%. Its nearest-rank p95 rose 2.35 ms. With 20 samples that percentile is the second slowest observation. There is too little evidence to draw a conclusion about rare stalls. GPUI's two medians differed by 32.15 ms. A ranking based on a single batch would be misleading.

### Where did time go?

We instrumented message processing, settling, dispatch to providers, native receipt, indexing, publication, applying the result, and building the main view. We ran the original build, changed the viewport alone, then enabled immediate delivery to running providers. Each column below is a separate **traced** series of ten warm clicks. Values are medians of per-click intervals in ms. Do not add medians or subtract the total of one experiment from the total of another to infer the cost of a function.

| Interval | [Before](../scripts/explorer/raw/rune-before.csv) | [Viewport](../scripts/explorer/raw/rune-viewport.csv) | [Both](../scripts/explorer/raw/rune-both.csv) | [GPUI](../scripts/explorer/raw/gpui.csv) |
| --- | ---: | ---: | ---: | ---: |
| Press to workspace send | 16.838 | 1.914 | 1.496 | 1.299 |
| Settled to enqueue | 15.917 | 20.467 | 0.010 | 0.019 |
| Index directories | 5.124 | 8.284 | 5.718 | 5.185 |
| Publish to apply | 11.366 | 10.999 | 14.278 | 0.039 |
| Apply including dependent views | 21.365 | 2.494 | 1.941 | 1.870 |
| Build main view | 3.340 | 0.353 | 0.280 | 0.413 |
| Press to visible | 124.170 | 118.520 | 104.980 | 92.310 |

**First hypothesis.** A filesystem scan or sort might account for most of the extra work. The first two hosts both spent about 5 ms indexing. The large difference appeared after the worker had published its answer. We turned to the size of the view the host wanted.

**Failure reproduced.** In a real Rune test window we expanded a list from one row to 10,000, collapsed it, then expanded it again. The failure on the original code was

```text
viewport 240000, built ListWindow { start: 0, len: 1000 }
```

Ten thousand rows at 24 points each gave the list its full content height. The offscreen spacers were influencing the viewport itself. The core cap at 1,000 limited damage, but still allowed far more work than a 600-point window needed. The underlying problem would survive a faster directory reader or a larger row cache.

**Change one.** [Rune list layout](../crates/moonframe-rune/src/render/containers.rs#L517) now opts into shrinking for a shrinkable, auto-height list in a column. A zero minimum alone left Rune's default shrink factor at zero. Preserve fixed heights, horizontal layouts and explicit opt-outs. [The regression test](../crates/moonframe-rune/src/tests/explorer.rs#L108) checks that the viewport fits and the first 64 rows suffice across both expansions. Apply time dropped by almost 19 ms. The visible median moved only 5.65 ms in this traced series. Indexing, input arrival and frame timing varied as well.

**Change two.** Rune polls before handling input. Moonframe used that poll to send the outbox. A click arriving during input missed the opportunity until the next poll. [The adapter](../crates/moonframe-rune/src/lib.rs#L445) now sends a ready batch from the message or action handler. It never starts a provider there. If any destination needs startup, it leaves the whole batch for the regular poll to preserve order. A secondary window still leaves delivery to the main window. [A real provider test](../crates/moonframe-rune/src/tests/explorer.rs#L154) clicks a control and receives the directory response before a second poll.

The two directions of the queue behave differently. The outgoing delay fell to 9.5 microseconds. The **return** trip from publication to apply still took 14.28 ms on Rune in that run. That is the next place to examine in the adapter. Check the time of the posted wake, when the foreground handler runs, and when poll drains the event. Avoid introducing an idle timer. The difference in press-to-send also merits repeated phase-controlled input before attributing it to layout.

## What happens after building a view?

We ran one more series per renderer, this time observing when the host reported a submitted frame. The extra probe is a diagnostic. It changes the work and adds logging.

| Median ms | [Rune](../scripts/explorer/raw/rune-submitted.csv) | [GPUI](../scripts/explorer/raw/gpui-submitted.csv) |
| --- | ---: | ---: |
| End of view build to callback | 0.719 | 4.262 |
| Callback to first captured text | 71.172 | 62.945 |
| Press to visible | 97.680 | 88.955 |

These callbacks are approximate landmarks. Rune reports a drawn frame and GPUI returns from platform draw. Neither tells us when the display scanned out the row. The residual includes any queued frames, platform work, compositor, virtualization and the sampling protocol. A later frame could contain the text. Host compilation also overlapped parts of these diagnostic runs. Treat this as evidence to calibrate the probe before changing either renderer. A useful control is to toggle a solid rectangle on the same click, then repeat with text, with a provider and with a real directory on physical hardware.

**Upstream decision.** Rune already has a suitable passive callback. Both correctness changes belong in Moonframe. The [GPUI patch and review notes](../scripts/explorer/upstream/README.md) provide a one-shot observer that creates no frame demand. We compiled it, tested the wake and delivery behavior, and ran the patched app. Stock GPUI remains supported. The patch is local and optional. It makes an interval observable and makes no speed claim.

## Would this help another application?

The [conversation list](../app/components/conversation-list.luau#L179) is our third component after Explorer and the Layout picker. Existing small lists still use an inline column. A bounded inbox opts into a scrolling list with fixed 64-point rows. A separate optional action exposes opaque conversation IDs for semantic clicks. Both use the same row and update logic.

```luau
local conversations = use "conversation-list"
return conversations {
    conversations = app.items or {},
    list_id = "threads",
    action = "inbox.open",
    selected = state.open,
}
```

[The identity test](../crates/moonframe-core/src/tests/semantic.rs#L302) uses 10,000 identically named conversations. An offscreen click fails. After revealing the end, the click selects thread 10,000. Reordering moves its selection and action reference with the ID. Removing the data makes that reference fail again. This proves logical selection in the built window. It leaves viewport anchoring, editable row state and dispatch to unbuilt rows open.

[The release benchmark](../crates/moonframe-core/examples/inbox_bench.rs) generates rows on demand in a native SharedList. Publishing alternates the ID order, then the workspace evaluates the real Luau component. We verify the selected action and the identity of the last row. Timers cover set_host and set_list_window separately. Source creation, the inspection checks, renderer layout and screen delivery are outside those intervals. These are [30 warm samples per condition](../scripts/explorer/raw/inbox.csv) on the host, separate from the VM experiments.

| Component | Rows read | Publish ms | Last window ms |
| --- | ---: | ---: | ---: |
| Inline 200 | 200 | 9.244 | n/a |
| Windowed 200 | 64 | 2.779 | 2.724 |
| Windowed 10,000 | 64 | 2.778 | 2.730 |
| Windowed 100,000 | 64 | 2.822 | 2.769 |

At the same 200 entries the windowed version saves about 70% of publish time by doing less work. The more useful finding is the invariant. Moving to the end also read exactly 64 rows. This carries across a 500-fold change in total size. A plain table can still cost linear time to construct or transfer, and the real file provider still enumerates and sorts the directory. The fixed height needs a typography and accessibility pass before broad adoption.

## Where the seven recommendations stand

1. **Semantics.** Three components now expose real targets. Add bounds and property origins to explain the viewport failure directly from inspection.
2. **Identity and actions.** Selection survives reorder. Specify typed parameters, enabled state, permissions and effects before offering a general invoke command. Practice on rename and selection under a live filter.
3. **Causal inspection.** Combine the bounded per-view history with the new host milestones. Next, propagate an opaque interaction ID and provider revision through replacement, cancellation, window wake and presentation. Test two overlapping actions. The present timestamp join assumes one click at a time.
4. **Isolation.** Explorer can replay a captured request and response without the original directory. Add a redacted, byte-limited inbox fixture with source identity, window position and two racing revisions. Compare observed selection, effects and visible ranges after replay.
5. **CLI.** The inspect, isolate, trace, replay and profile sequence still works. Generalize the protocol to accept an instance and a named action. Keep live access explicit, with independent permissions for actions, state and source.
6. **Luau.** Keep both optional props small. Gather evidence from a second editable or variable-height collection before standardizing keys and bindings. A shared row contract should explain the number of requested, built and visible rows.
7. **Language decision.** Keep Luau. Both diagnosed failures came from the host boundary. Continue the ten-component study and record where authoring, diagnostics, safe edits and replay actually break down.

**Recommended next experiment.** Type three filters quickly while a selected row moves. Make both Explorer and the inbox report which revision won, which work was discarded, how many rows were built and which frame first displayed the winner. Replay the same sequence in isolation. Success means the final selection is correct, stale results never become visible, work scales with the viewport, and an idle window stays idle. Repeat release builds on a physical 120 Hz Mac before claiming a frame budget or a Finder win.

## Evidence and limits

- Moonframe worktree based on `87ddec0f1426e7c896295909e5cf8f57943649cb`, including uncommitted experiments. Rust toolchain 1.100.1. GPUI 0.3.0 and Rune a8ca769. [Build labels, controls and commands](../scripts/explorer/README.md) and [artifact hashes](../scripts/explorer/raw/builds.sha256).
- Apple silicon macOS 27.2 VM, four virtual CPUs, 8 GB, 2560 × 1440 at 2×. One 720 × 550 point shell, no user layer, 10,000 empty sample files outside Git. Optimized development builds, assertions retained. Finder ran in list view. No cold-cache, energy, startup, scroll or physical display claim.
- [Tables and ranges](interaction-measurements.md) come from [report.py](../scripts/explorer/report.py). Raw stage CSVs store Unix press time in microseconds, elapsed time to first visible text in microseconds, changed pixel percentage and stage offsets from press in microseconds. The probe rounds to 0.01 ms. The first campaign stores milliseconds directly. Sample zero is retained but excluded from summaries. No other warm observation was trimmed.
- [A second inbox run](../scripts/explorer/raw/inbox-validation.csv) checked the stricter tail-read assertion during other build activity. It is excluded from the timing tables. We kept numerical samples and omitted private workspace captures. The trace target records scope names, which can be sensitive.
- Regression coverage includes Rune layout and provider delivery, GPUI scroll synchronization and named clicks, stale actions, latest-result cancellation, isolated replay after removing the source directory, and the upstream GPUI observer. Full application equivalence and general-purpose live inspection remain open.

## Follow-up on the recommended experiment

[The revision and replay journal](revision-replay.md) records the first
three-filter experiment, the stale delivery fix, list inspection on both
hosts, and the comparison of full and isolated replay. The generated
[tables](interaction-measurements.md) include the additional runs.

[The two-inbox replay](two-inbox-replay.md) then put two independent
workers in the same workspace. Both published request 2. Only the left
worker superseded it. The test keeps the right result visible while the
left worker waits and checks both scroll anchors after the final prepend.

## What review caught

- A Rune row jump used the height of the rows as the whole scroll extent.
  With 44 points of style padding, the last 30-point row began at 214 in
  a 200-point viewport. Passing the resolved top padding and clamping to
  Rune's measured maximum put it at 170. The regression checks the rendered
  rectangle, an explicit padding override and the next idle refill.
- The two-window click test first polled the main window after the click.
  That poll also published system appearance, legitimately waking the other
  window. Both windows now consume startup state before counting click wakes.
- A non-recursive project watch misses Git's per-repository and global
  exclude files. The provider resolves their locations at startup and when
  the root changes. Its existing tick compares file lengths and modification
  times, so unchanged rules require no new Git command or UI work. The
  regression creates and removes both files outside the watched listing.
  Redirecting the global path in Git config still requires a provider restart,
  and edits preserving both metadata fields can escape detection.
