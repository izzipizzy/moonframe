# Safe activation after scrolling

16 December 2026 · macOS 27.2 (26B123) · [Candidate deltas](../scripts/explorer/visible-press/) · [Raw guest receipts](../scripts/explorer/raw/visible-press/) · [Previous study](native-voice.md)

**Require a new press after revealing a hidden row.** Rune’s candidate did this through VoiceOver and direct AX requests. GPUI already discarded the hidden fallback press. Its candidate extends the guard to explicit button listeners and disabled buttons. It still needs a separate navigation or scroll gesture to reveal the row. The changes are in disposable upstream copies only.

## Dispatch

* The [Rune patch](../scripts/explorer/visible-press/rune.patch) checks that the drawn rectangle intersects its parent clip and window in points, and that the midpoint of the intersection passes Rune’s local pointer containment check. A press captures its node ID and visibility. At dispatch the runtime rechecks identity, path, permission, opacity, mounted and disabled state and handler presence. A request made while clipped, or clipped on dispatch, becomes ScrollIntoView only. It never saves a pending press. Accepted activations take the existing Action::Press path before interaction timing, live-only transaction handling and logging. Focus navigation is unchanged.
* The [GPUI patch](../scripts/explorer/visible-press/gpui.patch) keeps empty button rectangles in the current frame’s click map and gives disabled buttons an empty entry. It rejects Click on empty bounds before custom handlers and pointer fallback. The [earlier geometry candidate](../scripts/explorer/native-geometry/gpui.patch) already used the visible center and had no fallback entry for hidden buttons. The guest shell uses that fallback. Its results do not isolate the new custom-listener branch.
* These are primary button press candidates. They do not guard arbitrary link, menu, keyboard or provider actions. The Rune midpoint test is conservative for irregular clips. It can reject a partly exposed rotated corner. Neither patch solves arbitrary occlusion or defines identity for a new logical item that silently takes over the same live key. A reveal can require additional navigation through nested viewports. There is no background polling or per-frame visibility scan in Rune.

## Paired method

Each renderer used one locked debug executable. An experimental environment switch selected the previous native-voice geometry policy or the candidate at process launch. The clean diffs omit this switch. The previous geometry patches remain prerequisites. The [shell](../scripts/explorer/visible-press/main.luau) records only its synthetic button messages through a process provider. AX and VoiceOver ran in separate launches. Each qualified sequence was run once per policy and host. These are deterministic checks on a specific fixture, without latency or frequency estimates.

The window exposes 48 of 160 points of Target beside Neighbor, then a 48-point viewport over four 32-point buttons. Scrolling to the bottom fully hides First and Second. The probe checks the deepest accessible button at the same point before and after activation. A successful AX status alone cannot establish delivery. [The replay](../scripts/explorer/visible-press/replay.py) tests guest state, geometry, application receipts, negative controls and hashes. It attributes each receipt to the last input start using the guest clock. No receipt means none in the observed interval.


## Outcomes

| Real guest sequence | GPUI before | GPUI candidate | Rune before | Rune candidate |
| --- | --- | --- | --- | --- |
| AXPress on partial Second | Second | Second | Second | Second |
| AXPress on retained First after wheel | none | none | First | reveal only |
| Same AXPress again | none | none | First | First |
| Fresh AXPress on hidden Second after another wheel | none | none | Second | reveal only |
| VO-Space after wheel, without rerouting | none | none | First | reveal only |
| VO-Space again | none | none | First | First |
| Wheel again, route and press | Third | Third | Third | Third |

* [Before AX](../scripts/explorer/raw/visible-press/ax-before.log) and [after AX](../scripts/explorer/raw/visible-press/ax-after.log) both delivered Target at 20 points and Neighbor at 80. Target shows only 48 of 160 points. The feed point hit Third after the wheel. The first retained press changed that hit to First only in the Rune candidate. The before build delivered First while the hit remained Third. After another wheel the candidate revealed Second at the upper edge without delivery. Explicit AXPress still returned success for suppressed requests.
* [Before VoiceOver](../scripts/explorer/raw/visible-press/vo-before.log), [GPUI candidate](../scripts/explorer/raw/visible-press/vo-after.log) and [Rune candidate](../scripts/explorer/raw/visible-press/vo-wait.log) used the guest’s actual VoiceOver process. The off control gave no message. With both the process and AppKit flag active, routing by VO-Shift-Fn-F5 and pressing VO-Space delivered Target, Neighbor and First in turn. The tested press sequences above had no direct AXPress calls. On Rune the candidate returned First to y = 128 with height 32 before the second press. All four sequences reached Fourth via VO-Right and VO-Space. We did not record speech or independently identify the VoiceOver cursor.
* Disabled First stayed hidden through a press, with Third still at the sampled point. After manual scrolling it was disabled and did not fire. A retained Alpha followed its keyed row after reordering, then returned −25202 after removal and after reusing its key for Gamma. No replacement control fired. Both Rune policies also returned −25202 on the original First reference after the disable and re-enable cycle. [A fresh Rune probe](../scripts/explorer/raw/visible-press/fresh.log) found First enabled at y = 128, height 32. The point hit First and the new AX reference differed from the old one. A fresh AXPress and pointer click each delivered First once. GPUI kept its original First handle usable after re-enabling.
* Three [standalone Rune tests](../scripts/explorer/visible-press/press.rs) [failed before](../scripts/explorer/raw/visible-press/unit-before.log) and [passed after](../scripts/explorer/raw/visible-press/unit-after.log). They cover a disabled control with a live handler, two hidden requests queued before one frame and repeated reveal with visible and partial controls at 0 and ±0.3 radians. The first baseline failure in the rotation loop stops that test at 0 radians. The guest used axis-aligned controls only.

## Trial limits and failures

The [first Rune build](../scripts/explorer/raw/visible-press/first-build.diff) directly invoked the handler. It was superseded before the guest run to preserve normal press timing and logging. The final build retains Cargo’s warning about the path identity of Rune’s procwatch dependency. No performance inference is intended.

The first Rune candidate launch in vo-after.log lost focus to delayed Quick Start. A [standalone retry](../scripts/explorer/raw/visible-press/vo-retry.log) delivered only Fourth and failed the positive controls. [Extra settling alone](../scripts/explorer/raw/visible-press/vo-settled.log) still lost focus. The process can appear and disappear before the welcome dialog. The two [welcome](../scripts/explorer/raw/visible-press/welcome-reset.log) [resets](../scripts/explorer/raw/visible-press/reset2.log) used the guest Quick Start panel’s Turn Off VoiceOver button. Its AX call returned −25204 as the panel went away. Fresh state reads confirmed off. The final Rune candidate and both controls waited for the welcome bundle itself before Return. GPUI’s successful candidate used the initial probe. Timing, probes and concurrent host load varied. The same application binary per renderer and identical fixture were retained throughout. Only sequences passing the positive controls count as completed. [Final state](../scripts/explorer/raw/visible-press/end-state.log) confirmed no VoiceOver or Quick Start process. The pointer was restored, private folder removed, and guest suspended and released.

## Reproduction

Use the clean [combined GPUI patch](../scripts/explorer/visible-press/gpui-full.patch) on 0.3.0 and [Rune patch](../scripts/explorer/visible-press/rune.patch) on a8ca769. [Clean application hashes](../scripts/explorer/raw/visible-press/check-patches.log) cover the four touched files. The measured builds also include native-voice’s geometry dependencies. Run the first command below for offline replay with the retained evidence. Other steps need the local cached dependencies.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
press_check() { /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- timeout 270 "${@:2}"; }
p=scripts/explorer/visible-press
v=scripts/explorer/native-voice
press_check replay python3 -B "$p/replay.py"
press_check patches python3 -B "$p/verify-patches.py"
out=$(mktemp -d)
press_check base bash "$v/build.sh" "$out" stage
for engine in gpui rune; do press_check "$engine-delta" python3 -B "$p/stage.py" "$out" "$engine"; done
press_check gpui bash "$v/build.sh" "$out" gpui
press_check rune bash "$p/build-rune.sh" "$out"
press_check link python3 -B "$p/link.py" "$out"
press_check regression "$out/press" --nocapture --test-threads=1
# Expected negative control
press_check control env VISIBLE_PRESS_CONTROL=1 "$out/press" --nocapture --test-threads=1
press_check payload python3 -B "$p/guest.py" "$out/guest"
```

Follow [native-voice’s reservation and transfer procedure](native-voice.md#reproduce) on a disposable authorized VirtualMac with VoiceOver initially off. Use its transfer.py with the new guest folder. The following commands are guest-only, invoked separately through the same wrapped machine exec. The first candidate VO command produced one valid GPUI observation and a failed Rune launch. For a new run, use the welcome correction for both, and repeat the Rune candidate separately if needed.

```sh
shasum -a 256 -c stage.sha256 && swiftc main.swift -o probe && ./probe 0 state
python3 -B run.py after ax gpui rune
python3 -B run.py before ax gpui rune
# Supply the study's fresh.py and welcome.sh via guest stdin or a private transfer.
python3 -B fresh.py
bash welcome.sh
python3 -B run.py after vo gpui
python3 -B run.py after vo rune
python3 -B run.py before vo rune
python3 -B run.py before vo gpui
python3 -B run.py after ax rune
./probe 0 state
```

Between launches confirm the guest is back to its initial state. If startup stalls in Quick Start, use Turn Off VoiceOver in the panel and verify restoration. Never suppress welcome, change permissions or run input probes on the host. Remove the private stage, suspend and release.
