# Interrupted presses reached a live Luau button

**Stock GPUI delivered a stale message after the button was disabled and re-enabled while held.** Both Space and the primary mouse button reproduced this in Moonframe's headless application and in a macOS guest. The [standalone GPUI 0.3.0 candidate](../scripts/explorer/focus-policy/gpui.patch) stopped all four stale deliveries. Repainting the enabled button still let each ordinary release through. Two subsequent fresh presses each delivered exactly once in every case.

[CSV](../scripts/explorer/raw/button-interrupt/samples.csv) · [Guest records](../scripts/explorer/raw/button-interrupt/guest.jsonl) · [Stock headless](../scripts/explorer/raw/button-interrupt/stock-result.log) · [Patched headless](../scripts/explorer/raw/button-interrupt/patched-result.log) · [Build identities](../scripts/explorer/raw/button-interrupt/proof.log) · [Manifest](../scripts/explorer/raw/button-interrupt/checksums.sha256)

## Delivery

Each sequence shows the Luau count immediately before release, after release, after a fresh press and after one more press. Only interrupted cases appear below. The uninterrupted controls all added one on release and one on each fresh press.

| Host | Held input | Stock | Patched |
| --- | --- | --- | --- |
| Moonframe headless | Space | 1 → 2 → 3 → 4 | 1 → 1 → 2 → 3 |
| Moonframe headless | Mouse | 1 → 2 → 3 → 4 | 1 → 1 → 2 → 3 |
| macOS guest | Space | 9 → 10 → 11 → 12 | 8 → 8 → 9 → 10 |
| macOS guest | Mouse | 3 → 4 → 5 → 6 | 3 → 3 → 4 → 5 |

The [same Luau shell](../scripts/explorer/button-interrupt/main.luau) ran on both hosts. Target is a normal `ui.button` with a local `fire` message. Only that message increments the count in Luau `update`. Its sibling exposes the count and draw revision in its rendered label. There is no extra availability check in the receiver. The interrupted sequence holds input through a drawn disabled revision and a drawn re-enabled revision. The control holds through two drawn enabled revisions. Separate revision numbers distinguish a real enabled redraw from reading the same frame twice. Compare `up` against `ready` within a sequence. Guest counts accumulate across cases, so its keyboard baselines differ after the prior mouse interruption.

The [GPUI application tests](../scripts/explorer/button-interrupt/interrupt.rs) open Moonframe's existing E2E window, load the real shell and simulate separate input edges. Each case starts in a fresh window with one successful pointer click. The keyboard arm uses Tab to focus Target. Workspace messages drive the intervening state changes. Observations join the live shell state with the same count and revision in GPUI's rendered accessibility tree. AccessKit ID and element path stayed fixed, with increasing frame numbers. Click disappeared during the disabled frame and returned before release. Target held keyboard focus for Space and remained unfocused for the mouse. Both interrupted tests failed on stock, both redraw controls passed, and the patch passed all four.

The [guest driver](../scripts/explorer/button-interrupt/driver.swift) posted actual CGEvent edges to the foreground test window on macOS 27.2. AX set focus on Target for Space and on its sibling for the mouse. A [private worker](../scripts/explorer/button-interrupt/pipe.rs) accepts only `disable`, `redraw` and `enable` from the guest probe's pipe. It forwards those messages through the workspace on the application thread without blocking it. It cannot send `fire`. This avoids another key or click during a held gesture. The driver sampled the app's own rendered counter by AX and waited for each requested revision before proceeding. AXEnabled and AXPress availability tracked the transitions. The same AX object compared equal throughout each launch and Target stayed at the same 180 × 44 point bounds. Negative results are based on the observed post-release sample and the two later exact increments.

## Scope and controls

The [previous study](focus-policy.md) found that a pending input down could outlive all the click and drag bindings on a stable element. The same cancellation fix sufficed here without changing focus policy or Luau. No earlier accessibility patch was layered onto it. This test requires a rendered withdrawal of those bindings. It does not cover a state that changes back before rendering, swapping callbacks while bindings remain present, or release-mode builds. One guest launch per arm and one headless window per arm, input and case give functional evidence only. The 112 CSV rows are seven observations per sequence. AX confirms published state, with no pixel timing or VoiceOver claim.

The [first headless pilot](../scripts/explorer/raw/button-interrupt/pilot-unfocused.log) assumed a pointer click also established keyboard focus. All four focus assertions failed. The component intentionally prevents that transfer in gpui-kit `8ee238f`, `crates/component/src/button/button.rs`. The final tests check focus separately and require a successful enabled-only keyboard redraw. The [initial guest build](../scripts/explorer/raw/button-interrupt/stock-app.log) failed on redundant path qualification. The corrected helper is compiled only for the disposable guest app. The initial staging script also copied the window-agent example, which was never used. [Fresh staging](../scripts/explorer/raw/button-interrupt/restage.log) produced identical final fixture, application and patch inputs without that extra copy.

Source base was 3315d225 plus local changes. Both builds used locked offline Cargo, no default features, markdown enabled, and a cloned debug cache. The scratch Cargo path override pointed to a fresh copy of the pinned registry source with only the earlier diff applied at zero fuzz. The lockfile stayed identical. The [proof script](../scripts/explorer/button-interrupt/proof.py) compared every Rust source file under GPUI and found changes only in Div and its new regression module. It checked the registry and scratch Div source markers inside each binary. The guest verified both app hashes, the Luau fixture, probe source and runner before execution and [cleanup](../scripts/explorer/raw/button-interrupt/cleanup.log). Both runs restored the guest pointer, with VoiceOver off at both endpoints. The guest was cleaned, suspended and released. No production code or pins changed.

## Reproduce

Offline replay needs only the two sibling study directories under `scripts/explorer` and `scripts/explorer/raw`. It recomputes the CSV byte for byte, checks action delivery, frame order, identity, focus, build hashes, negative controls and the manifest. All seven tests passed after ZIP extraction. Deliberately changing the extracted CSV failed the CSV and manifest checks.

For a new build, use the full checkout, existing local dependencies and the [prior standalone patch](../scripts/explorer/focus-policy/gpui.patch). The optional APFS clone avoids a cold build. Use a new scratch directory. Run from the worktree root, retaining logs separately from the sealed results.

```bash
p=scripts/explorer/button-interrupt
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
button_check() {
    local label=$1
    shift
    /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$label" -- timeout 270 "$@"
}
button_check offline python3 -IB "$p/replay.py" -v
work=$(mktemp -d)
mkdir -p "$work/project/target"
button_check clone cp -cR target/debug "$work/project/target/"
button_check stage python3 -IB "$p/stage.py" "$work"
button_check guest-source python3 -IB "$p/stage.py" "$work" guest
for arm in stock patched; do
    button_check "$arm-link" bash "$p/build.sh" "$work" "$arm" tests > "$work/$arm-link.log" 2>&1 || break
    button_check "$arm-test" bash "$p/test.sh" "$work" "$arm" "$work/$arm-link.log"
    button_check "$arm-example" bash "$p/build.sh" "$work" "$arm" app || break
done
button_check proof python3 -IB "$p/proof.py" "$work"
button_check package python3 -IB "$p/guest.py" "$work"
```

The stock test command intentionally exits 101 with exactly the two interrupted cases failing. Continue the loop after that result. Each executable is copied from Cargo's printed location and checked for the expected test name. The guest example uses Moonframe directly. Its small stdin hook is excluded from test builds.

Only on the reserved moonframe-cast VirtualMac, claim and start in the background using the same wrapper and the [prior guest procedure](focus-policy.md). Keep the existing permissions and layout. Use a private guest directory created with `mktemp -d /tmp/voice.XXXXXXXX` and the guest gateway and interface addresses. Transfer via `button_check send python3 -IB "$work/send.py" "$work/payload" "$folder" "$gateway" "$peer"`. In that guest folder via wrapped `sheprd machine exec moonframe-cast --timeout 100`, run `shasum -a 256 -c stage.sha256`, `swiftc main.swift -o probe`, `shasum -a 256 probe` and `python3 -B run.py`. The runner starts only the two disposable binaries with `--no-user` and temporary state and cache paths. Save the JSON lines outside previous evidence. Verify the payload again, remove only those files and the compiled probe, remove the empty directories, suspend, confirm suspension and release the guest.
