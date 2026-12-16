# DevTools Save in a headless Rune window

15 December 2026. The [Save test](../crates/moonframe-rune/src/tests/save.rs#L291)
runs the shipped DevTools mod in a Rune mod window alongside a disposable
shell. Both headless runtimes share one workspace. The test clicks Source,
starts Inspect for DevTools, picks the shell text by position, then clicks the
textbox and sends Rune key events. It checks the field buffer and the
visible textbox's element text.

| Step | Save reason | Evidence |
| --- | --- | --- |
| Before the read reply | `no_text` | Clicking Save leaves just the read request for the source. |
| After reading the temporary file | `clean` | Neither the button nor Command-S requests a save. |
| Select all and type the first version | `dirty` | Save becomes enabled on a new revision. Command-S submits exactly that version. |
| Type the next version before delivering the first reply | `saving` | The button stays dimmed. Both routes refuse a second write. |
| Deliver the first reply and explicitly reload | `dirty` | The newer text remains visible both before and after reload. The shell draws the first version. |
| Click Save and deliver its reply | `clean` | The file contains the next version. After reload the shell draws it and the editor retains it. |

The main window installs a [read-only WindowAgent](../crates/moonframe-rune/src/tests/save.rs#L43)
with developer inspection. A trusted host pick selects `devtools` once.
The session discovers the owner, action `devtools.save` and ID `source`
from the public catalog without a supplied owner. It queries and explains
the current revision at each step. The disabled bit agrees with the
settled Rune button opacity and the declared reason. The declared effects
are write and reload. Invocation is denied even while enabled. Replies
are checked for the private fixture marker, source content and filename.

## One session through recovery and Save

The [combined test](../crates/moonframe-rune/src/tests/save.rs#L363)
picks DevTools once after the file loads clean. It uses direct
`AgentClient::submit` and Rune's main-window wake callback. The host
approves only the [reviewed hint](save-session.md) edit. Action access
stays read-only throughout.

Preview leaves the original hint visible. Apply changes it to “saves and
reloads this window” in the separate DevTools runtime. Typing a draft
makes strict undo stale. Recovery preview leaves the changed hint and
draft in place. Recovery restores “saves, and the window reloads” while
the Rune textbox still shows the draft and Save still explains `dirty`.
At that point no write has been requested and the file is unchanged.

Without clicking back into the editor, Command-S submits the exact draft.
The production worker writes it to the temporary shell. The test checks
the bytes, delivers the reply and reloads. The shell draws the new version
and the same agent reports `clean`. No stream timing is measured here.

## Enable project source files

The [Rune builder](../crates/moonframe-rune/src/launch.rs#L109) defaults to
no file access. For a trusted development project, give the embedder the
absolute path of an app layer. For example, with an absolute `project`
path, use

```rust
moonframe_rune::Moonframe::new("example")
    .app_dir(&project)
    .devtools_source(&project)
    .run()
```

Open the built-in mod in its own window with a shell control such as
`ui.row { window = "devtools", ui.text "Developer" }`. Click Pick there, then a
control in the main window and choose Source. This uses the picked
owner's loaded Luau file. Only enable this for a trusted toolbox, project
and component stack. The host checks paths and layer membership. It
doesn't authenticate the contents of a trusted folder.

[The grant](../crates/moonframe-rune/src/devtools.rs) is inert in sealed
builds. The main window accepts only the original toolbox DevTools path,
an approved app root and the selected project file. Package layers and
replacement DevTools mods cannot use it. A window agent grant by itself
doesn't enable file access. There is no installed-copy overlay. The
[denial test](../crates/moonframe-rune/src/tests/save.rs#L424) exercises
a wrong sender, an unpicked sibling and a replacement between submit and
delivery.

The first accepted request starts the workspace's bounded
[SourceFiles worker](../crates/moonframe-providers/src/source_files.rs).
Each completion posts a main-window `update_if` callback. It rechecks
trust and selection before delivering the original ticket with the
result. There is no timer or per-frame reply check. Closing the main
window drops the queue. A write already running may finish.

The tests use Rune's headless runtime with a channel for the actual
callbacks, so the test can delay delivery after the file changes.
They explicitly reload the workspace. Normal apps use the existing
watcher. Native window creation, OS event delivery, file watcher timing
and display presentation are outside these tests.

## Headless measurements

Apple M4 Max, macOS 27.0.1, unoptimized test build. Each condition used
four warmups and 16 samples. Run the targeted checks and probes with

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe-rune --lib -- tests::save:: devtools::tests:: --include-ignored --nocapture --test-threads=1
```

The first two probes keep inspection attached. The [input probe](../crates/moonframe-rune/src/tests/save.rs#L331) clocks
`Runtime::key` queuing “x” and then one `Runtime::frame(1./60.)`. That
frame must show “● Unsaved”. The median total was **1.105 ms**. Simulated
time advances without waiting for a refresh. Settling, inspection and
Backspace to reset the field are outside the measurement.

```csv
sample,key_ns,frame_ns,total_ns
0,125,1212292,1212417
1,209,1138875,1139084
2,167,1271666,1271833
3,125,1137500,1137625
4,84,1107208,1107292
5,125,1110959,1111084
6,83,1102709,1102792
7,125,1139666,1139791
8,42,1090375,1090417
9,42,1084333,1084375
10,41,1086167,1086208
11,83,1083625,1083708
12,41,1089084,1089125
13,42,1080917,1080959
14,42,1112750,1112792
15,41,1085375,1085416
```

The [file probe](../crates/moonframe-rune/src/tests/save.rs#L463) alternates
two short, valid sources. Timing starts after the shortcut has queued a
Save request. The main poll including submission took **0.013 ms** at
the median. From the same start through receipt of the worker wake took
**0.287 ms**. These intervals overlap. Running the completion callback
through `update_if`, including delivery to Luau, took **0.707 ms** at the
median. This measures a warm worker and temporary local files. Each
iteration verifies the exact bytes and clean state outside the timer.
No watcher, reload or scanout time is included.

```csv
sample,poll_ns,wake_ns,completion_ns
0,15459,313834,655750
1,8541,271333,713417
2,10208,273375,729500
3,12625,282542,667166
4,8416,235125,643583
5,11291,290958,709916
6,19042,309375,703916
7,9625,257333,702250
8,8084,235584,643708
9,13958,305250,738125
10,21458,334458,763500
11,19250,313041,726375
12,15334,310875,744250
13,12417,251792,661959
14,8583,267500,679458
15,18750,366833,745000
```

## Paired runs with and without inspection

The [paired test](../crates/moonframe-rune/src/tests/save.rs#L535) opens two
fresh Rune runtimes sharing a new workspace for each sample. Both use
the same test binary, temporary project, built-in DevTools and file worker
path. Each pair reverses the previous order. The inspection arm installs a
read-only agent, captures the clean owner after the read reply and discovers
the Save control. The other arm attaches no agent. Both use the same Inspect
Element pick to open the shell source.

The opening clock starts before constructing the app layers and stops
after clicking and checking focus in the loaded editor. It includes
runtime construction, the Source tab and element clicks, file read,
optional capture and discovery, and fixed batches of 30 simulated frames
to settle interactions. This is a warm-process setup cost. It cannot
estimate cold startup or the earliest usable frame.

The second clock starts immediately before `Runtime::key` with “z” and
stops after one `Runtime::frame`. The visible textbox must contain exactly
that insertion and the Unsaved label must be present. The inspection arm
checks the dirty explanation after timing. No frame waits for the display.

| Median time in ms | No agent | Capture and inspection | Median paired difference |
| --- | ---: | ---: | ---: |
| Open through focused editor | 432.298 | 436.064 | +1.336 |
| Key through first dirty frame | 1.491 | 1.426 | −0.004 |

The last column takes the median of the 16 within-pair differences
(inspection minus no agent). Inspection took longer in 11 of 16 openings
and 8 of 16 key samples. These data show no consistent direction for the
key interval. The earlier input probe reused an editor across keystrokes,
so use only the paired run to compare inspection settings.

```csv
pair,inspection,open_to_focus_ns,key_to_dirty_frame_ns
0,false,431813208,1533875
0,true,450108083,1710458
1,true,426337458,1307333
1,false,426175917,1547333
2,false,431563458,1364166
2,true,439392667,1558625
3,true,446134750,1423584
3,false,425297708,1314791
4,false,432783500,1297000
4,true,430280334,1541500
5,true,441819666,1337084
5,false,436209834,1301583
6,false,427272042,1484625
6,true,436676500,1307166
7,true,438708833,1608750
7,false,435330500,1560458
8,false,434463417,1530041
8,true,434609208,1618166
9,true,440127250,1442416
9,false,439618042,1496833
10,false,447160000,1498416
10,true,424892250,1428375
11,true,419112292,1307208
11,false,427212167,1349958
12,false,445091041,1606541
12,true,435450792,1318417
13,true,425773416,1297250
13,false,423611542,1450333
14,false,429042292,1364459
14,true,433507125,1643584
15,true,441818208,1306708
15,false,457861167,1850917
```
