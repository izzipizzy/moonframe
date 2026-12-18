# A private Inspect Element session in GPUI

The [builder](../crates/moonframe/src/launch.rs) keeps one grant. The last
call to `window_agent` or `capture_on_pick` replaces the previous one.
[Startup](../crates/moonframe/src/cli.rs) hands it to the initial
[MainWindow](../crates/moonframe/src/app/main_window.rs) after its app
entity exists. The shared provider hub never receives it.

The window holds the agent and a GPUI foreground task. A request wakes
the task through a futures channel. It accesses the original window
through a weak handle, drains the request and goes back to sleep. Reads
require no frame, timer, front-window lookup or polling. Closing the
window attempts [guarded undo](gpui-edits.md) and disconnects pending
replies.

Mod pop-outs share a workspace with their main window. The first test
with `left` open in both places showed a pop-out pick made the session
`ready`. The [inspector](../crates/moonframe/src/inspect.rs) now scopes
the agent to the main window. [Pick and cancellation handling](../crates/moonframe/src/app/picking.rs)
leave the grant waiting on a pop-out click or Escape. The ordinary
inspector still selects the pop-out element, and a later click in the
main window captures it there. Escape in the main window consumes the
grant. The older callback picker keeps its workspace scope.

## Reproduce

Run the [headless tests](../crates/moonframe/src/e2e/window_agent.rs) from
the repository root. The studio build uses Cmd-Alt-I and Cmd-R. Omit
`,studio` to dispatch the same GPUI menu actions directly because that
build leaves the developer shortcuts unbound.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked -p moonframe \
  --lib --no-default-features --features markdown,alacritty,docs,messaging,studio \
  -- e2e::window_agent --nocapture
```

The test copies the real conversation list, avatar, count bubble and
stylesheet into a temporary app. Its only grant is owner `left` and
ordinary input `left`. All rows are synthetic. The test writes the Luau
file directly, reloads the window and restores the original bytes through
a second reload. The client only requests status, verification and release.

## Observations on 15 December 2026

The first 32-row fixture scrolled but kept the default 64-row build range.
Its summary reported zero explicit list windows. With 128 rows, scrolling
4,416 points moved beyond the initial range. One more 203-point wheel
event left the viewport 11 points into row index 72. The unique red avatar
of `thread-74` moved from (10, 336) to (10, 133). Status went from
`waiting` to `ready` on the Inspect click at (26, 149), with one input and
one explicit list window.

Raw GPUI rectangles in logical points, ordered x, y, width, height, from
the studio run. The pane measured (0, 0, 360, 384). The picker hit the
initials at (17.5, 137.5, 17, 22.5), all visible. The ancestor row's
63-point content height sits inside the 64-point list stride. The avatar
bounds come independently from the painted scene.

| Stage | Selected row bounds from inspector | Avatar bounds | Draft preview | Down count | Original token matches / current |
| --- | --- | --- | --- | ---: | --- |
| Selected before Inspect | Unrecorded | 10, 133, 32, 32 | Draft: Sample | 1 | Waiting |
| Picked | 0, 117.5, 360, 63 | 10, 133, 32, 32 | Draft: Sample | 2 | true / true |
| After edit and reload | 0, 117.5, 360, 63 | 10, 133, 32, 32 | Unsent draft | 3 | false / false |
| After undo and reload | 0, 117.5, 360, 63 | 10, 133, 32, 32 | Draft: Sample | 4 | true / false |

At each step the same GPUI focus handle was focused before pressing Down.
Only the inbox column binds that key. Each press incremented its private
counter once. The selection, semantic row identity and draft text were
checked before each key. Verification used the original token before the
key at each stage, and again after the second key to check that changing
the counter alone still matched. Undo recovered the checked tree and read
set while the original revision stayed stale.

The inspector frame counter stayed unchanged while requests ran on the
GPUI executor. The tests also cover both grant orders and closing the
original window with a second main window open. The outstanding reply and
future submissions both disconnected. Focus and scrolling needed no changes.

These are headless GPUI checks with simulated input and explicit reload.
They do not exercise the file watcher, physical display, desktop focus,
a separate process or a virtual provider.
