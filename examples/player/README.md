# Player and Cabinet

Link both trusted profiles once from the repository root on macOS or Linux.

```sh
cargo run --locked -p moonframe-app -- app link examples/cabinet
cargo run --locked -p moonframe-app -- app link examples/player
```

## Drop a WAV into Player

Open Player and Cabinet independently. Run each command in a separate
terminal from the repository root. Both use the desktop feature and the
same `MOONFRAME_DESKTOP_PLAYER` binding to the trusted Player directory.

```sh
MOONFRAME_DESKTOP_PLAYER="$PWD/examples/player" cargo run --locked -p moonframe-app --features desktop -- --profile player
MOONFRAME_DESKTOP_PLAYER="$PWD/examples/player" cargo run --locked -p moonframe-app --features desktop -- --profile cabinet
```

GPUI accepts native file drops on macOS and Wayland. Drag one regular
WAV file from Cabinet or your file manager into the open Player window.
Playback starts when you drop it. Press **Stop** while the file loads or
plays. If Player rejects a second drop, **Stop** still controls the first
preview. When file drops are unavailable, Player shows instructions only.

## Play from Cabinet

Cabinet can also start a preview without an open Player window. Use the
Cabinet command above or run Cabinet with Rune.

```sh
MOONFRAME_DESKTOP_PLAYER="$PWD/examples/player" cargo run --locked -p moonframe-app --no-default-features --features rune,desktop -- --profile cabinet
```

Select a single WAV. Choose **Play with Player** from Actions & Tools, use
Option-Command-P on macOS or Ctrl-Alt-P on Linux, or press the browser button.
Change the selection. Audio follows the original snapshot and **Stop**
cancels that operation. Opening the file normally still uses Cabinet's
existing route. Unset the variable to remove the integration.

## Boundaries

The Player root declares one command. The starter reads the declaration
at launch and binds the host implementation for this run. Restart to change
that binding. The native host handles dropped files. Player’s Luau code
receives private playback status without paths or hover events. The window
that started a preview owns its controls. The audio helper is another copy
of the host executable with no window or capture device. The Unix-only
transport supports neither general desktop discovery nor detached playback
services.

A stale selection, a symlink in any path component, a changed file or a
second concurrent request fails before a new stream starts. The private
helper consumes one bounded audio snapshot, then exits. It stops on parent
disconnect. An unknown result after a disconnect requires a new user action.
The host does not replay. The helper is a trusted process with the same OS
permissions as the launcher.

## Verify

```sh
cargo test --locked -p moonframe-core --test player_drop
cargo test --locked -p moonframe-app --no-default-features --features gpui,desktop --bin moonframe desktop::tests
cargo test --locked -p moonframe-app -p moonframe-rune --no-default-features --features moonframe-app/rune,moonframe-app/desktop desktop::tests
```

The core tests drive the Player UI with private host replies. The app tests
exercise the real socket and synthetic PCM on a fake device.
For manual verification, keep an unsaved recording open, select a different
WAV in Cabinet and start playback with the keyboard. Check audible output,
keyboard focus, original selection, undo and recording state. Try Stop while
playing, then repeat with the integration disabled and use ordinary Open.
