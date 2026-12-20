# GPUI focus after AXPress

**Keep the [bound-listener candidate](../scripts/explorer/overlap-press/gpui.patch) unchanged.** With the previous [custom-press candidate](custom-press.md), a draft received the next character after three of eight AXPress requests. With bound listeners it received seven of eight. The only remaining transfer went to the button whose callback explicitly requested focus. Both builds retained the text already entered, including across focus changes. A skipped character never appeared later.

[Guest observations](../scripts/explorer/raw/press-focus/guest.jsonl) · [Per-request summary](../scripts/explorer/raw/press-focus/summary.json) · [Checksums](../scripts/explorer/raw/press-focus/checksums.sha256)

## What changed

One macOS 27.2 VirtualMac launch per build. Each request began with Draft focused, except Focus Draft which began on Plain. Each cell lists the callbacks in delivery order, the focused control after the request and whether the next D key appended `d`. All 16 AXPress calls returned success, including four calls with no callback for the intended control across the two builds (previous Back and Disabled, revised Back and Disabled).

| Request | Previous callbacks / focus / appended | Bound callbacks / focus / appended |
| --- | --- | --- |
| Press Plain | Plain / Plain / no | Plain / Draft / yes |
| Press Explicit | Explicit / Draft / yes | Explicit / Draft / yes |
| Press OptIn | OptIn / OptIn / no | OptIn / OptIn / no |
| Press Keep | Keep / Draft / yes | Keep / Draft / yes |
| Press Parent | Child then Parent / Child / no | Parent / Draft / yes |
| Press Child | Child then Parent / Child / no | Child / Draft / yes |
| Press Back | Front / Front / no | None / Draft / yes |
| Press Disabled | None / Draft / yes | None / Draft / yes |
| Focus Plain | None / Plain / no | None / Plain / no |
| Focus Disabled | None / Disabled / no | None / Disabled / no |
| Focus Draft | None / Draft / yes | None / Draft / yes |
| Pointer Plain | Plain / Plain / no | Plain / Plain / no |
| Pointer Keep | Keep / Draft / yes | Keep / Draft / yes |
| Pointer Back center | Front / Front / no | Front / Front / no |

The previous fallback synthesized mouse-down and mouse-up at the center. The [revision](overlap-press.md) calls only the bound click handler after eligibility checks. That removes incidental mouse focus, parent bubbling and redirection to a blocking neighbor. Explicit supplied a dedicated accessibility listener. OptIn called `window.focus` itself. Keep prevented the default mouse-down behavior. Front covered the middle of Back, leaving both sides exposed. The revised fallback declined the covered center. The pointer still reached Front there.

**Separate focus from activation.** An unconditional focus call would steal draft input from Plain. Restoring the old focus after every callback would undo OptIn. Keep the explicit Focus path, allow application callbacks to choose focus, and document the change for applications relying on incidental pointer focus. This is a compatibility recommendation for the measured controls.

**Disabled remained focusable in this fixture.** The focus-tracked Div had a disabled accessibility node with its listener still attached. GPUI advertised both Click and Focus. Both macOS trees exposed AXEnabled false and AXPress, and reported AXFocused as writable. AXPress left Draft focused with no callback. Setting AXFocused true instead moved keyboard focus to Disabled and the next D did not reach Draft. A separate GPUI test clicked the already focused disabled node and observed no activation. This does not establish general macOS focus policy or pointer behavior on disabled widgets.

## Evidence and limits

The [fixture](../scripts/explorer/press-focus/main.rs) registers GPUI focus handles and emits synthetic receipts through a worker. Its [text field](../scripts/explorer/press-focus/field.rs) uses ElementInputHandler and EntityInputHandler with selection at the end. It starts with `seed` and accepts only `d`. The [GPUI tests](../scripts/explorer/press-focus/tests.rs) enter one character, request the action, check retained text and focused handle, then exercise the keyboard path. The [previous control](../scripts/explorer/raw/press-focus/custom-14.log) passed 10/14. Plain, Parent, Child and blocked Back failed. The [revision](../scripts/explorer/raw/press-focus/revised-14.log) passed 14/14, including explicit Focus followed by Click and refocusing Draft. The initial 13-case logs predate the disabled Focus test.

The [Swift driver](../scripts/explorer/press-focus/driver.swift) sent CGEvents in the guest using virtual key 2 with no modifiers. It read each control's AXFocused flag before the request, after it and after the key. The app-wide focused-element query returned AXWindow throughout. Per-control flags, GPUI focus and action receipts, field edit receipts and the AXValue shape and length agreed. An initial key established `seedd`. A final pointer refocus and key yielded lengths 11 and 15 respectively, without resets or lost prior text. The receipt collector timestamped stdout reads on the guest clock. Replay groups actions before the key and edits from key to sample. These are single observations after settling, with no latency, VoiceOver navigation, composition or full editor claims.

The [first pilot](../scripts/explorer/raw/press-focus/guest.log) exited at preflight without events. The guest used a [French layout](../scripts/explorer/raw/press-focus/guest-layout.log). The final driver allowed that layout and verified the resulting character through receipts. The [initial replay assumption](../scripts/explorer/raw/press-focus/replay-pilot.log) required a focus notification to follow the click. Pointer Plain could notify on mouse-down first. Replay checks callback order separately and requires all focus receipts and their exact payloads. VoiceOver was off at both endpoints. Both pointer restores succeeded. The private payload was [removed](../scripts/explorer/raw/press-focus/cleanup.log) and the guest suspended and released. No settings, pins or production code changed.

## Reproduce

The first check needs only this study's source and raw directories and standard Python. For a fresh native build, follow [overlap-press](overlap-press.md) first, keeping its `cache` and `work` scratch directories and original artifact paths. The [linker](../scripts/explorer/press-focus/link.py) consumes those read-only. The [previous](../scripts/explorer/raw/press-focus/custom-app.log) and [revised](../scripts/explorer/raw/press-focus/revised-app.log) library hashes match the prior GPUI 0.3.0 and corresponding macOS platform builds. The previous test executable intentionally exits with four failures.

```bash
p=scripts/explorer/press-focus
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
focus_check() {
    local name=$1
    shift
    /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$name" -- timeout 270 "$@"
}
focus_check replay python3 -IB "$p/replay.py" -v
out=$(mktemp -d)
for arm in custom revised; do
    for task in app tests; do
        focus_check "$arm-$task" python3 -IB "$p/link.py" "$cache" "$work" "$out" "$arm" "$task"
    done
done
focus_check control "$out/custom-tests" --nocapture --test-threads=1
focus_check bound "$out/revised-tests" --nocapture --test-threads=1
focus_check payload python3 -IB "$p/guest.py" "$out"
```

For a fresh guest run use the exclusive moonframe-cast claim and background start procedure in [overlap-press](overlap-press.md). Keep the existing permissions and keyboard layout. Use the guest's private temporary folder, gateway and guest address with `focus_check send python3 -B "$out/send.py" "$out/payload" "$folder" "$gateway" "$peer"`. Only inside that folder via wrapped `sheprd machine exec moonframe-cast --timeout 100`, run `shasum -a 256 -c stage.sha256`, `swiftc main.swift -o probe`, `shasum -a 256 probe` and `python3 -B run.py`. Save new output separately. Remove only those staged files and probe, remove the empty folder, suspend, verify and release.
