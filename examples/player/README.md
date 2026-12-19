# Player and Cabinet

Link both profiles once from the repository root. Set the Player binding
to the trusted Player directory in each terminal you use to launch an app.

```sh
cargo run --locked -p moonframe-app -- app link examples/player
cargo run --locked -p moonframe-app -- app link examples/cabinet
export MOONFRAME_DESKTOP_PLAYER="$PWD/examples/player"
```

## Drop a recording into Player

On macOS or a Wayland desktop, open Player in its own GPUI window.

```sh
cargo run --locked -p moonframe-app --features desktop -- --profile player
```

Drag one local WAV file from your file manager into the Player window.
Playback starts when you drop the file. Choose **Stop** or press **Esc**
while the file loads or plays. A rejected second drop leaves the original
recording and its Stop control in place. When playback finishes, drop another
recording to start a new preview.

![Dragging a WAV from Finder onto Player on macOS](../../docs/screenshots/player-file-drop.png)

The native host receives the file and reads a bounded snapshot. The Luau
window receives playback status and an operation handle. If the host lacks
native drop support or the explicit Player binding, the window shows
instructions for using Cabinet instead.

## Play a selection from Cabinet

For a cross-app drop, leave Player open and start Cabinet in a second
terminal. Drag a WAV onto the highlighted area. GPUI supports normal file
drags on macOS and Wayland. In Rune on macOS, hold **Option–Command**
before dragging out of Cabinet. This keeps ordinary and Option-only moves
and copies within Cabinet. To run Player with Rune, use the Rune command
below with `--profile player`. The pinned Rune backend does not support
native file drags on Wayland. There, use GPUI for dragging or invoke the
command directly.

Open Cabinet with the same trusted Player binding. Choose either renderer.

```sh
cargo run --locked -p moonframe-app --features desktop -- --profile cabinet
cargo run --locked -p moonframe-app --no-default-features --features rune,desktop -- --profile cabinet
```

Select a single WAV. Choose **Play with Player** from Actions & Tools, use
Option-Command-P on macOS or Ctrl-Alt-P on Linux, or press the browser button.
Cabinet shows the status and Stop control for that preview. Changing the
selection leaves the original snapshot playing. Ordinary **Open** continues
to use Cabinet’s existing route.

## Boundaries

The Player root declares one command. On startup, the host checks the
declaration and binds the trusted implementation for that run. Restart to
change the binding. Unset `MOONFRAME_DESKTOP_PLAYER` to disable the integration.
Cabinet and Player can run independently. Each host starts a headless copy
of its own executable to play a single snapshot. The helper opens no
capture device and has the same OS permissions as the launcher.

A stale selection, a symlink in any path component, a changed file or a
second concurrent request fails before a new stream starts. The helper
exits after playback or on parent disconnect. If the result is unknown
after a disconnect, check playback before trying again. The host never
replays the request automatically.

## Verify

```sh
cargo test --locked -p moonframe-core --test player_drop
cargo test --locked -p moonframe-app --no-default-features --features gpui,desktop --bin moonframe desktop::tests
cargo test --locked -p moonframe-app -p moonframe-rune --no-default-features --features moonframe-app/rune,moonframe-app/desktop desktop::tests
```

The core tests exercise the Player profile with synthetic host replies.
The process tests exercise the real socket and synthetic PCM on a fake
device. For manual checks, drag a WAV over Player and leave without dropping
it. Playback should stay idle. Drop it, check audible output and try Stop.
Then keep an unsaved recording open and play another WAV from Cabinet using
the keyboard. Check focus, selection, undo and recording state, then disable
the integration and verify ordinary Open.
