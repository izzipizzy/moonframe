# Relay search through macOS accessibility and AppKit

Both guest applications accepted **AXPress** on Bea and delivered the
private selection to the synthetic provider. Both filtered to Bea on
a real `b` key event, restored all three rows on Delete and committed
`仮名` exactly once. The GPUI [input change](../crates/moonframe/src/input/accessibility.rs)
made the search field discoverable. **A focus discrepancy remains.**
The GPUI field says it is focused, but asking macOS for the focused
element still returns the window.

## What the guest reported

| Query | GPUI before | GPUI after | Rune in both pairs |
| --- | --- | --- | --- |
| Center of Bea row | AXButton | AXButton | AXGroup, parent is the button |
| Search point | AXGroup | AXTextField | AXTextField |
| Field in window tree | Absent | Present | Present |
| Field AXFocused before click, then after typing | Unavailable | False, true | False, true |
| App AXFocusedUIElement after click, typing and commit | AXWindow | AXWindow | AXTextField |
| AXValue and AXSelectedTextRange after typing | Unavailable | b, (1, 0) | b, (1, 0) |
| AXValue and AXSelectedTextRange after commit | Unavailable | 仮名, (2, 0) | 仮名, (2, 0) |

The paired [before](../scripts/explorer/raw/visible-native/before-unmark.jsonl)
and [after](../scripts/explorer/raw/visible-native/after-unmark.jsonl) runs
used identical staged files except for the GPUI executable. The matched
[direct before](../scripts/explorer/raw/visible-native/before-direct.jsonl)
and [direct after](../scripts/explorer/raw/visible-native/after-direct.jsonl)
give the same results above. Each row button exposed an action and the
Bea label included “Bea 9:42 Bye”. The field name check looks for the
exact placeholder “Search people or messages…” in AXTitle, AXDescription
or AXPlaceholderValue. GPUI matched throughout after the change. Rune
matched when empty and idle, with no match during typing or composition.

A [separate focus check](../scripts/explorer/raw/visible-native/focus-unmark.jsonl)
queried the system-wide element, the application and the focused window
after typing and again after commit. The system and app agreed in each
case, AXWindow for GPUI and AXTextField for Rune. Both window objects
returned -25205 for the focused-element attribute. The probe records the
role only for a result owned by the target PID. A follow-up for GPUI is
to trace the responder-to-accessibility focus handoff and repeat these
two queries after any fix.

## Where composition ends

The [test-only native driver](../scripts/explorer/visible-native/Mark.m)
links into disposable builds of the two window_agent hosts. A local
AppKit event monitor consumes three V keydowns. On the key window's
actual first responder it calls `setMarkedText` with か, replaces that
with かな, then calls `insertText` with 仮名. The [external probe](../scripts/explorer/visible-native/probe.swift)
continues to query macOS independently. The provider received no
intermediate search and its rows stayed unchanged until commit. GPUI
exposed the two preedit values through AX after the change. Rune exposed
an empty value while its AX selection moved to offsets 1 and 2.

| Mode | GPUI marked lengths | Rune marked lengths | Next Delete observed by provider |
| --- | --- | --- | --- |
| Direct insert | 1, 2, 0 | 1, 2, 2 | GPUI sent 仮, Rune sent nothing |
| Explicit unmarkText after insert | 1, 2, 0 | 1, 2, 0 | Both sent 仮 |

Lengths and offsets use UTF-16 units. The native client's selectedRange
was (1, 0), (2, 0), (2, 0) in GPUI and NSNotFound in Rune. This is a
different query from AXSelectedTextRange. In pinned winit 0.30.13,
`src/platform_impl/macos/view.rs` implements selectedRange at line 263.
Its keyDown handler clears a committed mark and consumes the triggering
key after interpretKeyEvents (lines 460 to 484). Direct injection skips
that enclosing call. The explicit end control accounts for this difference.
A full input-method session, candidate selection and cancellation remain
untested. The direct result alone cannot establish a system IME bug.

## Scope and records

On 17 December 2026 the reserved VirtualMac guest ran macOS 27.2 at
2560 × 1440 pixels and 2× scale. The [fixture](../scripts/explorer/visible-native/stage.py)
copies the shipped Relay sidebar, style and components into a 260 pt
column below an 84 pt spacer. A [local process](../scripts/explorer/visible-native/worker.py)
publishes three synthetic conversations. There is no account, live
messaging service, proposal or reload in this exercise. The row and
search probes are separate from the [layout review](relay-integrated.md).

The probe checks guest model, existing event and accessibility permissions,
front process, pointer target owner and keyboard layout. Search is clicked
20 pt above the All tab at the Bea row's horizontal center. B and Delete
are guest CGEvents. Timestamps order actions and provider receipts on the
same guest clock. The waits allow state to settle. They measure neither
frame timing nor presentation. No screen capture, VoiceOver speech,
independent human review or physical display validation was performed.

The [raw directory](../scripts/explorer/raw/visible-native/) includes
the [startup failures](../scripts/explorer/raw/visible-native/pilots.log),
the [first direct run](../scripts/explorer/raw/visible-native/pilot.jsonl),
a second pair (`direct` and `unmark` with `stage.sha256`), the matched
pairs and final focus check. The guest agent reset twice while resuming.
The first US-only guard exited 4 before sending input. Allowing the
existing French layout retained the same B and V keycodes. No layout or
permission changes were needed. [Restoration checks](../scripts/explorer/raw/visible-native/guest.log)
covered front application, pointer warp status in each trace, layout,
VoiceOver state, process exit, removal of the private guest directory
and returning the machine to suspended and unreserved.

## Reproduce

From the checkout, replay the eight saved pairs offline. The assertions
check the recorded differences, including the outstanding focus issue.
They do not count that issue as resolved.

```sh
python3 -B scripts/explorer/visible-native/replay.py
```

For a fresh guest run, build sequentially because the examples share a
target filename. Keep this folder private and use a fresh stage path.

```sh
out=$(mktemp -d)
probe=scripts/explorer/visible-native
bash "$probe/build.sh" "$out" gpui
bash "$probe/build.sh" "$out" rune
python3 -B "$probe/stage.py" "$out/guest"
```

Check availability and other users first. Only proceed on an exclusively
reserved, idle moonframe-cast guest with existing permissions and a
supported layout. Record the initial machine state. Use the native-voice
transfer helper with a fresh guest directory created by
`mktemp -d /tmp/voice.XXXXXXXX` and the private bridge and guest addresses.

```sh
python3 -B scripts/explorer/native-voice/transfer.py "$out/guest" "$folder" "$bridge" "$guest"
```

Inside that directory in the guest only, verify and run the current probe.

```sh
set -e
shasum -a 256 -c stage.sha256
swiftc main.swift -o probe
original=$(./probe 0)
for mode in direct unmark; do
    python3 -B run.py "$mode" > "$mode.jsonl"
    test "$(./probe 0)" = "$original"
done
```

Retrieve the two JSONL files and stage manifest separately from archived
captures. Check both exit codes in each pair, the restoration flags and
provider receipts. Remove the private guest folder, restore the previous
machine state and release the reservation. The current probe includes the
extra focus queries. The earlier executables are identified by their
hashes and are not bundled.
