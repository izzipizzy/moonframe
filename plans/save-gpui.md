# Saving DevTools Source in headless GPUI

The [studio tests](../crates/moonframe/src/e2e/devtools_save.rs#L79) run
a temporary shell with a copy of the shipped DevTools mod, the real
components and stylesheet, and no user layer. Cmd-Alt-J opens the dock.
Cmd-Alt-I and a click pick the shell. The test clicks the Source tab and
editor at their recorded positions. The initial text comes from the
[host read](../crates/moonframe/src/app/devtools.rs#L203).

The host passes the drawn Save button's owner to `finish_capture_pick`.
A second Inspect click would change the file under edit. WindowAgent has
read-only actions with inspection and no extra app inputs. Its client
sends `{"method":"actions"}` without naming an owner. It uses the returned
owner and the unique disabled, supported, unambiguous item's action and ID
to query Save. It verifies `devtools`, `devtools.save` and `source`, then
explains the returned revision.
Checks cover the disabled bit, clean and dirty reasons, and the absence
of fixture text and filename in both replies. All writes use native input.

## File worker

A pick now forwards the selection's requests immediately. The first
asynchronous test timed out before the Source click because a read
previously waited for an unrelated event to flush it. The fixture waits
for the actual read wake before clicking that tab.

The [GPUI session](../crates/moonframe/src/app/devtools/source.rs)
lazily starts one [ordered worker](../crates/moonframe-providers/src/source_files.rs)
per workspace. The host authorizes the sender and passes the app layers
and the signed-bundle overlay resolver. Only the worker resolves paths
and reads or writes files. Its wake channel resumes a weak GPUI task
which drains replies without a timer. The host rechecks Developer Mode,
owner source and trusted roots. The Luau editor checks each reply's
ticket, including when an old request names the same file.

A same-source reload can race a completed write and keeps the worker.
Root changes, loss of trust, leaving Developer Mode and closing the main
window drop the session and its listener. The host clears an interrupted
ticket while the editor is trusted, or when the tools return. Dropping
the queue cancels pending jobs. A write already running may finish.

## Observations on macOS, 15 December 2026

- [Shortcut and button](../crates/moonframe/src/e2e/devtools_save.rs#L264).
  Clicking Save and pressing Cmd-S while clean leave the original inode
  in place. Typing `x` enables Save. Cmd-S writes the exact shell with
  title `xprivate` and returns Save to clean. Typing `y` before Cmd-R
  leaves `xyprivate` in the native editor and Luau state, still dirty,
  while the reloaded shell title is `xprivate`. Clicking Save writes
  `xyprivate`. A second Cmd-R loads that title and Save stays clean.
- [Input during Save](../crates/moonframe/src/e2e/devtools_save.rs#L324).
  A test-only channel holds the real worker after its read wake. Cmd-S
  returns with Save disabled and reason `saving`. The native editor accepts
  `y` and another Cmd-S while the original bytes remain on disk. After
  release and a reload, disk and baseline contain `xprivate`, the editor
  and Luau text contain `xyprivate`, and Save is dirty again.
- [Late Revert](../crates/moonframe/src/e2e/devtools_save.rs#L436).
  Release the earlier read before the queued Save. Its stale reply leaves
  the newer Save pending. The next wake confirms the exact newer draft.
- [Window close](../crates/moonframe/src/e2e/devtools_save.rs#L461).
  Keep the workspace alive while closing the window with a queued Save.
  The worker disconnects, disk stays unchanged and the draft survives
  without a pending ticket.
- [Changed trust](../crates/moonframe/src/e2e/devtools_save.rs#L549).
  Replace the editor with a package before releasing a read. The delivery
  check disconnects the worker and leaves the replacement state unchanged.
- [Hint recovery and native Save](../crates/moonframe/src/e2e/devtools_save.rs#L375).
  One window and one private agent session use the [reviewed hint
  pair](save-session.md) with `ApplyUndoAndRecover`. After Source loads
  clean, the test submits requests through `AgentClient::submit` and lets
  the main window drain them. It checks the inspector's laid-out text
  without forcing a refresh. Preview leaves “saves, and the window reloads”
  in place. Apply draws “saves and reloads this window”. Typing `x` in the
  native editor makes Save dirty and undo returns `stale`. Recovery preview
  leaves the reviewed hint visible. Recovery restores the original hint
  while the native editor and Luau state keep the draft. The temporary
  shell still has its original bytes. Without another click, Cmd-S writes
  the exact draft, Save returns to clean, and the DevTools module on disk
  remains byte-for-byte unchanged.

The [file watcher](../crates/moonframe/src/app/watch.rs#L20) is disabled
in tests. Reload uses the real Cmd-R handler.

## Reproduce

Run the functional cases from the repository root. To repeat the paired
probe, replace the arguments after `--` with
`e2e::devtools_save::first_dirty_frame --ignored --nocapture --test-threads=1`.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe --lib --no-default-features \
  --features markdown,alacritty,docs,messaging,studio \
  -- e2e::devtools_save --nocapture --test-threads=1
```

## Save through verified file bytes

Five serial invocations of the shortcut and button case per build on
the same Mac. Both unoptimized builds had inspection active. The baseline
used the earlier synchronous test binary. The worker samples used the
first passing async build before the final cancellation and redraw checks.
These builds also differ in Luau ticket handling and discovery, so the
figures describe the full test paths and cannot isolate worker overhead.

Start just before simulated keystrokes or mouse down/up. Dispatch ends
when the GPUI simulation returns, which drains runnable tasks and can
include fast worker replies. Verified ends after the wake, executor drain
and exact byte comparison. The baseline performed the write inside
dispatch. Pointer movement, forced settling, agent checks and Cmd-R
are outside these intervals. All columns are milliseconds.

| Run | Sync key verified | Worker key dispatch | Worker key verified | Sync click verified | Worker click dispatch | Worker click verified |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 4.919041 | 4.101292 | 4.219834 | 4.192333 | 4.577542 | 4.700958 |
| 2 | 3.547167 | 1.679750 | 4.576042 | 4.307875 | 2.488208 | 6.783000 |
| 3 | 4.114917 | 4.333709 | 4.459959 | 4.203917 | 4.804875 | 4.858750 |
| 4 | 4.132500 | 3.806625 | 3.913292 | 4.326333 | 4.574333 | 4.677291 |
| 5 | 3.610042 | 3.846416 | 3.963041 | 5.341125 | 5.180583 | 5.290292 |
| Median | 4.114917 | 3.846416 | 4.219834 | 4.307875 | 4.577542 | 4.858750 |

## First dirty frame

The [ignored probe](../crates/moonframe/src/e2e/devtools_save.rs#L498)
uses one unoptimized binary, a fresh headless app and temporary project
per trial, four warmup pairs and sixteen measured pairs. The order
alternates. GPUI's element inspector records layout in both cases. Only
the enabled arm installs WindowAgent, captures the clean owner with read
and inspection grants and discovers Save. No live request runs during
the keystroke.

Opening starts just before workspace creation, after fixture setup. It
includes the real read, dock and tab interactions, harness settling,
optional capture and discovery, focus, caret placement and clean text
check. This is a warm process. The key timer starts before simulating
`x` and ends on simulation return. The probe requires exactly one new
inspector frame, a fully visible “● Unsaved” label and the native editor
value containing `xprivate`, without forcing a refresh. Checks after
the key are outside its timer. These are headless wall times. They say
nothing about physical presentation, watcher latency or cold launch.

The 15:19:30 PST run on 15 December 2026 passed all 40 frame checks.
For the sixteen measured pairs the median key time was 1.8055 ms
without WindowAgent and 1.839 ms with it. The median paired difference
(enabled minus absent) was +33.5 µs. Individual samples overlap. The
opening medians were 250.547 and 253.334 ms, with a paired median
difference of +1.271 ms. The small sample does not establish a general
cost for inspection.

```csv
phase,pair,agent,open_to_ready_us,key_to_dirty_us
warmup,0,false,462028,2826
warmup,0,true,266662,1799
warmup,1,true,246897,1628
warmup,1,false,244752,1595
warmup,2,false,260325,2042
warmup,2,true,254693,1989
warmup,3,true,248573,1849
warmup,3,false,246727,2147
sample,4,false,249147,1787
sample,4,true,247521,2109
sample,5,true,255747,1986
sample,5,false,254755,2030
sample,6,false,253870,1978
sample,6,true,250124,1816
sample,7,true,249488,1674
sample,7,false,244645,1687
sample,8,false,244402,1613
sample,8,true,259825,2009
sample,9,true,257653,1772
sample,9,false,258059,1739
sample,10,false,254524,2201
sample,10,true,259141,1876
sample,11,true,255277,1760
sample,11,false,250099,1706
sample,12,false,250995,1975
sample,12,true,259205,2077
sample,13,true,257547,1820
sample,13,false,258216,1689
sample,14,false,247153,1832
sample,14,true,250773,1754
sample,15,true,249472,1813
sample,15,false,260904,1846
sample,16,false,255183,1824
sample,16,true,255574,1858
sample,17,true,246902,1797
sample,17,false,248953,1659
sample,18,false,249841,1887
sample,18,true,251391,1892
sample,19,true,249112,1884
sample,19,false,245729,1759
```
