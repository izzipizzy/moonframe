# What changed on screen after a reviewed Inbox edit?

16 December 2026 · macOS 27.2 VirtualMac2,1 · [GPUI trace](../scripts/explorer/raw/inbox-desktop/gpui.json) · [Rune trace](../scripts/explorer/raw/inbox-desktop/rune.json) · [Command timings](../scripts/explorer/inbox-desktop/commands.csv)

The [second review example](second-review.md#try-it) asks a trusted terminal
to approve a component-wide change from “Draft: ” to “Unsent draft: ” in a
temporary copy of the shipped Inbox. Only row two contains a draft. Clicking
a different conversation while the decision is pending invalidates that
preview. A script drove one final debug process per host with the same
[review steps](../scripts/explorer/inbox-desktop/run.py). It clicked through
the guest OS, waited for the response to each terminal command and took
nine single-window images per process. No human made a review decision.

## Observations

| After | GPUI | Rune |
| --- | --- | --- |
| Decline with row two selected | [No change](../scripts/explorer/figures/inbox-desktop/gpui-declined.png) | [No change](../scripts/explorer/figures/inbox-desktop/rune-declined.png) |
| Select row three and attempt stale approval | [Original](../scripts/explorer/figures/inbox-desktop/gpui-stale.png) | [Original](../scripts/explorer/figures/inbox-desktop/rune-stale.png) |
| Fresh approval and reload | [Edited](../scripts/explorer/figures/inbox-desktop/gpui-applied.png) | [Edited](../scripts/explorer/figures/inbox-desktop/rune-applied.png) |
| Select row four and approve a fresh undo | [Restored](../scripts/explorer/figures/inbox-desktop/gpui-restored.png) | [Restored](../scripts/explorer/figures/inbox-desktop/rune-restored.png) |
| Return to row three | [Original](../scripts/explorer/figures/inbox-desktop/gpui-reselected.png) | [Original](../scripts/explorer/figures/inbox-desktop/rune-reselected.png) |

The [GPUI](../scripts/explorer/raw/inbox-desktop/gpui-pixels.json) and
[Rune](../scripts/explorer/raw/inbox-desktop/rune-pixels.json) comparisons
count positions with different decoded pixel values across the entire
image within one renderer. Decline and stale approval both changed zero.
Applying changed 3,407 pixels on GPUI (x 66–331, y 221–236) and 3,541 on
Rune (x 66–338, y 188–204). The full bounding boxes were on the draft
preview line. Undo changed the same counts in the same rectangles even
though another row was selected. Returning to row three after undo
reproduced the pre-edit window exactly in both trials.

Each image used the logical window dimensions, with cursor and shadows
excluded. Different font metrics and title bars make cross-renderer pixel
counts unsuitable for ranking. These observations test the settled result.
They cannot rule out a transient flash, prove every other draft would
change, or establish how quickly an operator understood the change.
The command CSV stops at terminal replies. The driver waits one second
before requesting load status. That wait is outside the command clock.

## Reproduce

Use the two [Inbox builds](second-review.md#try-it) with cargo build in
place of cargo run, omitting all arguments after the example name. The
[manifest](../scripts/explorer/raw/inbox-desktop/inputs.sha256) links the
executables to the final builds after the shared test module fix.
In a fresh folder in an authorized, reserved macOS guest place the two
executables as inbox-gpui and inbox-rune, plus the
[observer](../scripts/explorer/inbox-desktop/observe.swift) and driver.
The driver requires existing event and screen capture permissions.
The observer checks the frontmost PID, binary name and window size.
Check the row coordinates against the [GPUI](../scripts/explorer/figures/inbox-desktop/gpui-calibration.png)
and [Rune](../scripts/explorer/figures/inbox-desktop/rune-calibration.png)
calibrations before a new run. Use a new directory per attempt.

```sh
swiftc -O -parse-as-library observe.swift -o observe
shasum -a 256 run.py observe.swift inbox-gpui inbox-rune observe
python3 -B run.py rune rune-repeat
python3 -B run.py gpui gpui-repeat
```

For retention, the final directory names lose the -repeat suffix. Each
trace.json becomes HOST.json, stderr.log becomes HOST.log.gz and each
image gets a HOST- prefix. The replay checks each image hash and the
recorded command sequence. The optional compiled observer decodes the
images again without a live window. From the measurement kit directory
in either the repository or the extracted ZIP run the following.

```sh
python3 -B inbox-desktop/replay.py
swiftc -O -parse-as-library inbox-desktop/observe.swift -o /tmp/inbox-observer
python3 -B inbox-desktop/replay.py --observer /tmp/inbox-observer
```

The [raw directory](../scripts/explorer/raw/inbox-desktop/) keeps both
pilots. Vision text recognition failed on the first click in both renderers'
initial trials with a Foundation error. Those traces use the earlier
example builds. The second attempt used calibrated positions on the final
builds. A reused output directory was refused before launch. With new
directories GPUI finished and Rune refused its first click when its
height changed from 655 to 649. The final observer keeps the width check
and requires enough height for all target rows. Both final trials used
the same observer. The failed pilots and strict calibration are excluded.
