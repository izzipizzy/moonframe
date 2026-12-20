# Disabled focus and activation in GPUI

**Make activation eligibility explicit.** On the [bound-listener GPUI build](overlap-press.md), setting the AccessKit disabled flag alone stopped AXPress delivery. The same custom Div still responded to Space, Return and the pointer. Removing its click handler and its tab stop blocked those activations while allowing a deliberate focus request. The two experiments use the same executable and differ only in application policy.

[Derived CSV](../scripts/explorer/raw/focus-policy/summary.csv) · [Native observations](../scripts/explorer/raw/focus-policy/guest.jsonl) · [Offline replay](../scripts/explorer/focus-policy/replay.py) · [Checksums](../scripts/explorer/raw/focus-policy/checksums.sha256)

## Guest results

One launch per arm on the reserved macOS 27.2 VirtualMac, with 26 steps per launch. A separate Switch changed the Target's state via AXPress while Target held focus. The [GPUI fixture](../scripts/explorer/focus-policy/main.rs) registered tracked focus handles, mapped Tab and Shift-Tab to GPUI traversal and logged real callbacks. The [AppKit comparison](../scripts/explorer/focus-policy/native.swift) used an NSButton between two NSTextFields in a key view loop. The GPUI neighbors were buttons. The comparisons describe each configuration under the guest's existing settings.

| Observation | GPUI flag only | GPUI guarded | AppKit NSButton |
| --- | --- | --- | --- |
| Tab from Before while enabled | Target | Target | After |
| Explicit Focus while enabled | Target | Target | Target |
| Enabled AXPress and Space | Both fire | Both fire | Both fire |
| Focus after disabling Target | Target | Target | After |
| AXPress advertised while disabled | Yes | No | Yes |
| Disabled AXPress callbacks | 0 | 0 | 0 |
| Space and Return just after disable | Both fire | Neither | Neither |
| Tab from Before while disabled | Target | After | After |
| Shift-Tab from After while disabled | Target | Before | Before |
| Disabled AXFocused writable | Yes | Yes | No |
| Explicit Focus from Before while disabled | Target | Target | Before |
| Space after that focus request | Fires | Silent | Silent |
| Disabled pointer click | Fires | Silent | Silent |
| Re-enable, focus, Space, AXPress and pointer | All three fire | All three fire | All three fire |

All explicit AX operations returned success. Even the disabled NSButton focus write returned success while focus stayed on Before. AppKit Space and Return after disable were sent with another control focused. Tab skipped the native button even when enabled, so this run cannot attribute its Tab behavior solely to being disabled. The probe kept the guest's keyboard settings intact. VoiceOver was off at both endpoints. This study measures application focus and callbacks, with no VoiceOver navigation or performance claims.

The [driver](../scripts/explorer/focus-policy/driver.swift) re-read the AX tree after each action and recorded each control's own AXFocused flag. For GPUI, focus changes also produced app receipts. The CSV records post-action enabled state and focus, click recipients, AX return code when applicable, and Target's AXFocused writability and AXPress availability. It excludes Switch's enable/disable acknowledgments from the click column. Each receipt was attributed from request start until the post-settle sample on the same guest clock. Replay checks transitions, absent callbacks, exact counts and recovery against the original observations.

## Where the policies live

GPUI 0.3.0 Div advertises Focus for a tracked or focusable element and Click for a click listener. Its keyboard path pairs Space or Return down/up. The bound AXPress candidate validates the accessible node separately. AccessKit 0.24.1, consumer 0.38.0 (`Node::is_focusable`) and macOS 0.26.3 (`node.rs`, `set_focused`) distinguish disabled state from support for focus. Thus a tracked disabled Div can still be focused. A generic ban would also block deliberately discoverable controls. The [W3C authoring guide on disabled controls](https://www.w3.org/WAI/ARIA/apg/practices/keyboard-interface/#focusabilityofdisabledcontrols) describes a similar tradeoff between skipping disabled controls and discovering items inside a composite. It is a web analogy only.

Moonframe passes disabled state to `GpuiButton` in `crates/moonframe/src/render/elements.rs`. Pinned gpui-kit `8ee238f` in `crates/base/src/button.rs` lines 293–314 removes the listener and tab stop, suppresses disabled mouse-down propagation and tracks the disabled button only while it already holds focus. This allows traversal away without forcibly choosing a neighbor. The guarded guest Div deliberately keeps tracking after departure. Its explicit refocus result cannot be attributed to the shipping button.

## A release after re-enabling fired an old press

**The [standalone candidate](../scripts/explorer/focus-policy/gpui.patch) cancels pending input when a rendered control loses all click, auxiliary click and drag listeners.** It makes no focus-policy changes. This finding came from a separate headless test after guest release.

Hold Space or the left mouse button on a focused, enabled target. Draw the disabled state, draw enabled again under the same ID, then release. GPUI delivered the release to the newly eligible handler. This also happened with the actual pinned [gpui-base Button and Root](../scripts/explorer/focus-policy/kit.rs) on stock GPUI. The stale click occurred after re-enabling. A complete press while the kit button was disabled was inert, and focus could leave in either direction. This does not demonstrate dispatch to a Moonframe Luau message or an OS-level interrupted press.

| GPUI test fixture | Before | With cancellation |
| --- | --- | --- |
| Pinned kit component on the bound build | [2/4](../scripts/explorer/raw/focus-policy/kit-control.log) | [4/4](../scripts/explorer/raw/focus-policy/kit-fixed.log) |
| [Custom Div and traversal](../scripts/explorer/focus-policy/tests.rs) | [5/7](../scripts/explorer/raw/focus-policy/bound.log) | [7/7](../scripts/explorer/raw/focus-policy/fixed.log) |
| [Minimal listener removal](../scripts/explorer/focus-policy/lifecycle.rs) | [0/2](../scripts/explorer/raw/focus-policy/old-life.log) | [2/2](../scripts/explorer/raw/focus-policy/fixed-life.log) |
| [Retain drag while withdrawing click](../scripts/explorer/focus-policy/drag.rs) | [1/1](../scripts/explorer/raw/focus-policy/old-drag.log) | [1/1](../scripts/explorer/raw/focus-policy/fixed-drag.log) |

The [stock kit control](../scripts/explorer/raw/focus-policy/kit.log) also passed 2/4. The minimal tests passed [2/2 on clean GPUI with only this diff](../scripts/explorer/raw/focus-policy/clean-life.log). Those tests use the same source as the added upstream test module, compiled as an external test executable. There was no full upstream test run. The [patch application](../scripts/explorer/raw/focus-policy/stage.log) used zero fuzz on both GPUI 0.3.0 and the scratch bound variant. The later [clean application](../scripts/explorer/raw/focus-policy/clean-stage.log) produced the same source hashes.

GPUI saves pending presses in keyed interactive state. The focus generation can stay unchanged across this transition. Layout now drops the saved down state when the control has no remaining click or drag bindings. In this pin, GPUI allocates the keyboard state alongside the mouse state when it registers those bindings. Checking for that allocation leaves hover-only state alone. Holding through ordinary redraws and pressing again after cancellation both worked. An ongoing drag binding still supported mouse-down, handler change, movement past threshold and release. When other click or drag bindings remain, this patch intentionally does not infer which listener was replaced. It cannot detect an intermediate disabled state that never rendered. Production pins, application code and the earlier AXPress patch are unchanged.

## Reproduction

For offline checks, copy just `scripts/explorer/focus-policy` and `scripts/explorer/raw/focus-policy` with the same relative paths. The Python standard library replay recomputes the CSV byte for byte and checks native transitions, callbacks, expected failures, source hashes and library identities. For a fresh build on macOS, first follow [overlap-press](overlap-press.md) using the pinned local dependencies. Keep the original `cache`, bound `work` and corresponding Cargo artifacts available. The [linker](../scripts/explorer/focus-policy/link.py) reuses the prior artifact paths, and [kit.py](../scripts/explorer/focus-policy/kit.py) resolves each pinned dependency using the original Cargo fingerprint. Execute from the repository root.

```bash
p=scripts/explorer/focus-policy
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
focus_check() {
    local name=$1
    shift
    /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$name" -- timeout 270 "$@"
}
focus_check replay python3 -IB "$p/replay.py" -v
out=$(mktemp -d)
focus_build() {
    focus_check "$2-link" python3 -IB "$p/link.py" "$cache" "$1" "$out" revised "$2"
}
focus_build "$work" app
focus_check payload python3 -IB "$p/guest.py" "$out"
focus_build "$work" kit
focus_check stock-kit "$out/kit-tests" --test-threads=1 --nocapture
mkdir "$out/control"
cp -R "$work/rlib" "$work/artifacts.jsonl" "$out/control/"
focus_check stage python3 -IB "$p/stage.py" "$work" "$out/patched"
focus_check compare cmp "$out/patched/gpui.patch" "$p/gpui.patch"
focus_check clean python3 -IB "$p/clean.py" "$work" "$out/clean"
for base in patched clean; do
    focus_check "$base" python3 -IB "$p/../custom-press/compile.py" "$out/$base"
done
for base in control patched; do
    focus_check "$base-kit-build" python3 -IB "$p/kit.py" "$out/$base"
    focus_build "$out/$base" kit
    focus_check "$base-kit" "$out/kit-tests" --test-threads=1 --nocapture
done
for base in "$work" "$out/patched"; do
    for task in tests lifecycle drag; do
        focus_build "$base" "$task"
        exe=$task
        if [ "$task" = tests ]; then exe=revised; fi
        focus_check "$task" "$out/$exe-tests" --test-threads=1 --nocapture
    done
done
focus_build "$out/clean" lifecycle
focus_check clean-life "$out/lifecycle-tests" --test-threads=1 --nocapture
```

Expect the stock and control kit runs, original bound traversal and original listener-removal suites to exit with the two interrupted-input failures each. The [first kit compilation](../scripts/explorer/raw/focus-policy/kit-link.log) needed a cloned focus handle to end the borrow before focusing. The [patched compiler log](../scripts/explorer/raw/focus-policy/patch-compile.log) retains the unused backtrace warning.

For guest reproduction use exclusive background claim and start of moonframe-cast per [press-focus](press-focus.md). Verify the existing guest access and input source without changing them. The first [readiness check](../scripts/explorer/raw/focus-policy/resume.log) preceded resume. From a new guest directory and the private guest bridge addresses, use `focus_check send python3 -IB "$out/send.py" "$out/payload" "$folder" "$gateway" "$peer"`. Only in that guest folder through wrapped `sheprd machine exec moonframe-cast --timeout 100`, run `shasum -a 256 -c stage.sha256`, `swiftc main.swift -o probe`, `swiftc native.swift -o native`, `shasum -a 256 probe native` and `FIXTURE_GUEST=1 python3 -B run.py`. Store new results separately. All three guest runs restored the pointer. Recheck the manifest, remove only the staged files and two compiled executables, remove the empty directory, suspend, confirm and release. [Guest cleanup](../scripts/explorer/raw/focus-policy/cleanup.log) completed before the other trials.
