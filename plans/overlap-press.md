# GPUI overlap and macOS AXPress

[Standalone GPUI 0.3.0 patch](../scripts/explorer/overlap-press/gpui.patch) · [Delivery summary](../scripts/explorer/raw/overlap-press/summary.json) · [Guest records](../scripts/explorer/raw/overlap-press/guest.jsonl) · [Checksums](../scripts/explorer/raw/overlap-press/checksums.sha256)

All 16 AXPress requests returned success. The [previous custom-press patch](custom-press.md) sent four of eight requests to at least one unintended control. The revision delivered seven requests exactly once to their intended targets and declined one whose fallback point was blocked. No other control received that press.

| Requested control | Previous receipts | Revised receipts |
| --- | --- | --- |
| Back, center covered by blocking Front | Front | None |
| Front | Front | Front |
| Custom, explicit callback beneath Shield | Explicit | Explicit |
| Shared, center beneath nonblocking Glass | Glass | Shared |
| Parent | Child, Parent | Parent |
| Child | Child, Parent | Child |
| Glass | Glass | Glass |
| Shield | Shield | Shield |

One launch per arm on the reserved macOS 27.2 guest, using the same [GPUI fixture](../scripts/explorer/overlap-press/overlap.rs). Each 240 × 44 point control shared its center with an 80 × 44 control. The app logged receipts through a channel to a worker. The guest collected them between consecutive request starts, with a settling interval after the last action. This is a delivery check without latency claims. Both pointer controls reached Front at the covered center and Back at the exposed edge. The OS position query returned AXWindow for these points, so delivery is established by the callbacks. VoiceOver stayed off. Both runs restored the guest pointer successfully. The private guest directory was removed and the guest suspended and released. No host input, permission changes or production edits.

## Candidate policy

The previous fallback dispatched window-wide mouse-down and mouse-up events at the clipped center. That allowed another listener to intercept the press, siblings to receive it or child and parent to both run. The revision binds the actual Div hitbox ID and click callbacks to the validated accessibility node during paint. On fallback it checks the current frame’s hover hit list at that center and invokes only the bound callbacks with the existing mouse click payload. A blocking layer can remove the target from the list. A nonblocking sibling cannot steal its callback. A control without a binding gets no synthesized pointer fallback. The binding and native dispatch are guarded for non-Wasm builds.

Explicit listeners still take precedence after the existing visibility, geometry and enabled checks. They can activate an eligible target behind another control, even where a pointer would hit the neighbor. Synthetic leaves still require an explicit listener. This deliberately distinguishes direct semantic activation from coordinate-based fallback. A blocked center suppresses fallback even if a side remains exposed. No alternate point is searched.

The [headless control](../scripts/explorer/raw/overlap-press/custom.log) passed 22/25 and the [revision](../scripts/explorer/raw/overlap-press/revised.log) passed 25/25, including the original 20 cases. The [supplemental capture test](../scripts/explorer/overlap-press/pointer.rs) used a second real canvas hitbox. The [previous press](../scripts/explorer/raw/overlap-press/pointer-custom.log) released its capture and fired down, click, up. The [revision](../scripts/explorer/raw/overlap-press/pointer-revised.log) retained capture and fired only click. Physical-path test events still produced down, click, up in both. The first [pilot](../scripts/explorer/raw/overlap-press/pointer-revised-pilot.log) expected a different mouse-up ordering.

**Compatibility limits.** Applications relying on mouse-down, mouse-up, event bubbling, pointer movement or incidental mouse focus changes may need explicit activation logic. Focus transitions themselves were not measured. Native pointer handling was left intact. The revision retains callback references for eligible Div controls each active accessibility frame. Large-tree overhead, a Wasm build, the complete upstream unit suite, VoiceOver navigation and repeated trials remain unverified. The earlier limits on non-axis transforms and late ancestor changes still apply.

## Reproduce

From the workspace root, the first check also runs from a standalone kit containing only this study and its raw directory. It uses the Python standard library. To rebuild, first follow [custom-press](custom-press.md) through its patch verification. Set `cache` to that retained scratch folder, with its original Cargo artifacts still available. The measured build reused it read-only. The pinned macOS platform crates were relinked for each GPUI rlib using the cached Cargo artifact paths, feature lists and Apple shader outputs. Platform and app hashes are in the [control](../scripts/explorer/raw/overlap-press/app-custom2.log) and [revised](../scripts/explorer/raw/overlap-press/app-revised2.log) logs. Retained failures include [optional capture framework selection](../scripts/explorer/raw/overlap-press/platform-custom.log) and [a missing TaskExt import](../scripts/explorer/raw/overlap-press/app-custom.log). An initial guest agent poll preceded resume. The next poll confirmed the agent and existing permissions.

```bash
p=scripts/explorer/overlap-press
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
overlap_check() {
    local name=$1
    shift
    /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$name" -- timeout 270 "$@"
}
overlap_check replay python3 -IB "$p/replay.py" -v
work=$(mktemp -d)
overlap_check stage python3 -B "$p/stage.py" "$cache" "$work"
overlap_check gpui python3 -B "$p/../custom-press/compile.py" "$work"
for arm in custom revised; do
    for task in platform app tests pointer; do
        overlap_check "$arm-$task" python3 -B "$p/link.py" "$cache" "$work" "$arm" "$task"
    done
done
overlap_check custom "$work/custom/tests" --test-threads=1
overlap_check revised "$work/after/tests" --test-threads=1
overlap_check capture-control "$work/custom/pointer" --test-threads=1
overlap_check capture-revised "$work/after/pointer" --test-threads=1
overlap_check patch python3 -B "$p/stage.py" "$cache" "$work" patch
overlap_check apply python3 -B "$p/verify.py" "$work"
overlap_check payload python3 -B "$p/guest.py" "$work"
```

Both old control commands intentionally fail. The scratch test runner uses two private-access adapters and resolves the fixture module path externally. The [fresh application](../scripts/explorer/raw/overlap-press/apply.log) applied the single diff to pristine GPUI with zero fuzz, verified all five implementation file hashes against scratch, and included the tests without adapters.

For native reproduction, claim and background-start only the dedicated guest with `sheprd machine claim moonframe-cast` and `sheprd machine start moonframe-cast` under the same wrapper. Verify the agent and existing access. In the guest create a fresh `mktemp -d /tmp/voice.XXXXXXXX` and obtain the default gateway and en0 address. On the host run `overlap_check send python3 -B "$work/send.py" "$work/payload" "$folder" "$gateway" "$peer"`. Through wrapped `sheprd machine exec moonframe-cast --timeout 100` in that guest folder, verify `shasum -a 256 -c stage.sha256`, compile `swiftc main.swift -o probe`, hash the probe and run `python3 -B run.py`. The driver limits input to the fixture PID and verifies foreground and point ownership. Recheck hashes, remove only the payload and probe, remove the empty directory, suspend the guest, verify suspension and release its claim.
