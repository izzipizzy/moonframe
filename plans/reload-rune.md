# Rune Save through a real filesystem notification

15 December 2026. The [watcher tests](../crates/moonframe-rune/src/tests/save/reload.rs)
drive the shipped DevTools Source editor and a shell in two headless Rune
runtimes sharing one workspace. Each run uses two new temporary folders.
One holds the shipped DevTools, stylesheet and top-level Luau components.
Only the other, containing the editable shell, receives the
[project file grant](save-rune.md#enable-project-source-files). The test
picks the shell through hit testing, lets the worker read it, focuses the
textbox, selects all and types a valid replacement.

Rune's Command-S handler submits the draft through the main window's
request handling. The [file worker](../crates/moonframe-providers/src/source_files.rs)
replaces `main.luau` and posts its reply. Independently, the production
[watcher](../crates/moonframe-rune/src/watch.rs) receives filesystem events
and wakes the host. Only the test driver waits on channels, with a five
second timeout. The first main frame in response to the wake runs the
[normal poll](../crates/moonframe-rune/src/lib.rs#L888) and commits once.
The test checks that “private original” disappeared and “private first”
has positive opacity and a visible rectangle. There is no manual reload,
invalidation, synthetic file event or loop looking for the new text.

| Order or failure | What the test observed |
| --- | --- |
| [Receipt before the reload frame](../crates/moonframe-rune/src/tests/save/reload.rs#L144) | The editor accepted the first version as clean while the committed shell still showed the original. The first watcher frame showed the first version. The saved bytes matched exactly. |
| [New input before reload](../crates/moonframe-rune/src/tests/save/reload.rs#L184) | With the callback held, the editor accepted another version. Reload preserved the entire pending source state including the ticket. The late receipt advanced the saved baseline to the first version. The next draft stayed visible and dirty. |
| [Editor replacement](../crates/moonframe-rune/src/tests/save/reload.rs#L210) | After the real wake, a higher layer shadowed DevTools with identical code. Reload picked that path. Delivery refused the completed write's reply and revoked access. The first version was already on disk. |
| [Failed rename and retry](../crates/moonframe-rune/src/tests/save/reload.rs#L235) | A directory at the selected path caused a real write failure. The editor showed the error, cleared the pending ticket and retained the draft and original baseline. Restoring the original file and starting the watcher allowed a successful retry. |

## Reproduce

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe-rune --lib -- tests::save:: --test-threads=1
cargo test --locked -p moonframe-rune --lib -- --ignored --exact tests::save::reload::measure_watched_saves --nocapture --test-threads=1
```

## Wall times

Apple M4 Max, macOS 27.0.1, rustc 1.100.1, unoptimized test build.
Eight consecutive fresh projects in one process, no samples discarded.
Other work was running on this machine. Each row gives cumulative
`Instant` nanoseconds from just before `Runtime::key` for Save. The worker
records its post time and the watcher timestamps its own wake. The driver
records the return from the receipt's `update_if` and the start and return
of the first watcher frame. This probe processes the receipt first even if
a wake has already arrived. Its state assertions before the frame are
included in elapsed time. Setup, initial read, typing, checking the new
frame and reading the final disk bytes are outside the timed interval.

```csv
sample,post_ns,receipt_ns,watch_ns,frame_start_ns,frame_end_ns
1,2282125,3086416,155757500,155772000,341235625
2,2289708,3252958,13354042,13371333,202741167
3,2198667,3046084,13462292,13482709,208848917
4,2164708,2991500,14352875,14369458,206899291
5,2119625,3104458,13822042,13841792,206856167
6,1757666,2523833,149176166,149193000,319702708
7,1907583,2738542,14106167,14121792,196977292
8,1931209,2685334,12418834,12430375,201483250
```

| Endpoint | Median (ms) | Range (ms) |
| --- | ---: | ---: |
| Save to worker post | 2.142 | 1.758–2.290 |
| Save to accepted receipt | 3.019 | 2.524–3.253 |
| Save to watcher wake | 13.964 | 12.419–155.758 |
| Save to changed frame return | 206.878 | 196.977–341.236 |
| Watcher frame alone | 189.211 | 170.510–195.366 |

Every measured frame exceeded 8.33 ms. The production poll still calls
[`Workspace::reload`](../crates/moonframe-core/src/workspace/load.rs#L17)
synchronously. That call rereads the component library and loads the shell
and mods. The frame interval includes all of that work plus the rest of
poll, layout and Rune frame construction. These measurements cannot
attribute time to the individual stages. Two of the eight notifications
also took over 140 ms from Save.

The headless driver steps Rune at a nominal 1/60 second per input or
wake. That virtual step contributes no artificial delay to the wall
clock. The test uses real filesystem events and the real file worker,
with channels in place of the OS window event loop. It omits provider
startup, background icon reload (disabled in test builds), GPU submission
and screen presentation. A successful write can outlive its editor.
Refusing its receipt does not undo the bytes on disk. Queue cancellation
and release display latency are outside this test.
