# Player and Cabinet

On macOS or Linux, link Cabinet once from the repository root with
`cargo run --locked -p moonframe-app -- app link examples/cabinet`.
Then run either command below with the trusted Cabinet profile. The desktop feature and an explicit Player binding are both
required. The environment variable points at the Player declaration folder.
The only child the host starts is another copy of its own executable.

```sh
MOONFRAME_DESKTOP_PLAYER="$PWD/examples/player" cargo run --locked -p moonframe-app --features desktop -- --profile cabinet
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
that binding. Running the profile by itself displays instructions. The audio
peer deliberately has no window and opens no capture device. The browser
shows its status. No general desktop discovery or detached transport is
installed. The current transport is Unix-only.

A stale selection, a symlink in any path component, a changed file or a
second concurrent request fails before a new stream starts. The private
helper consumes one bounded audio snapshot, then exits. It stops on parent
disconnect. An unknown result after a disconnect requires a new user action.
The host does not replay. The helper is a trusted process with the same OS
permissions as the launcher.

## Verify

```sh
cargo test --locked -p moonframe-app --no-default-features --features gpui,desktop --bin moonframe desktop::tests
cargo test --locked -p moonframe-app -p moonframe-rune --no-default-features --features moonframe-app/rune,moonframe-app/desktop desktop::tests
```

These tests exercise the real socket and synthetic PCM on a fake device.
For manual verification, keep an unsaved recording open, select a different
WAV in Cabinet and start playback with the keyboard. Check audible output,
keyboard focus, original selection, undo and recording state. Try Stop while
playing, then repeat with the integration disabled and use ordinary Open.
