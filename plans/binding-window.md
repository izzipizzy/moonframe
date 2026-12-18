# Held input on a live Luau button

**The revised GPUI patch canceled all four invalid releases in a macOS 27.2 guest.** Stock and the previous patch each delivered four unwanted Luau messages. All three builds delivered the five valid releases, including both callback replacements, and each of the 54 fresh presses across builds arrived exactly once.

| Held sequence | Stock callback | Prior callback | Revised callback |
| --- | --- | --- | --- |
| Pointer or Space, enabled redraw | old | old | old |
| Pointer or Space, replace while enabled | new | new | new |
| Pointer or Space, disable then rebind | new | new | none |
| Space with a matching repeat | old | old | old |
| Space with a repeat after disabling then rebinding | new | new | none |
| Space repeat alone, then release | old | old | none |

Each cell names the Luau message delivered on release. Two inputs in one row mean two separate trials with the same outcome. With a pointer down across a disabled frame, stock and prior both showed counts of 6 → 7 → 8 → 9 across ready, up and two fresh presses. Revised showed 6 → 6 → 7 → 8. For Space the corresponding sequences were 15 → 16 → 17 → 18 and 14 → 14 → 15 → 16. On a canceled release the last receipt can still say new from a previous press. An unchanged count distinguishes that from another delivery.

[Per-step CSV](../scripts/explorer/raw/binding-window/samples.csv) · [Guest traces](../scripts/explorer/raw/binding-window/guest.jsonl) · [Build proof](../scripts/explorer/raw/binding-window/proof.log) · [Checksums](../scripts/explorer/raw/binding-window/checksums.sha256)

## How the binding changes

The [Luau shell](../scripts/explorer/binding-window/main.luau) binds a real ui.button to either old or new. Either message increments a count and stores its own name in Luau update. A sibling renders the count, last receipt, bound name and revision. The [worker from button-interrupt](../scripts/explorer/button-interrupt/pipe.rs) forwards only enable, disable or redraw to the workspace. None can increment the count or send either callback. Here enable binds old, disable withdraws primary click and redraw binds new. A new revision is visible even when the binding stays the same.

The [scratch renderer](../scripts/explorer/binding-window/stage.py) adds one on_drag binding directly to Target's GPUI interactivity. It uses a unit payload and empty preview. This makes the ordinary button a control with two possible gestures while enabled. In pinned gpui-kit 8ee238f, component Button exposes the underlying base interactivity. The base skips attaching on_click while disabled and keeps the same element. The drag listener remains in place during that interval. The scratch extension is identical in all three apps. This is a host capability added for the experiment. The production Luau button API has no such addition.

The [guest probe](../scripts/explorer/binding-window/driver.swift) posts separate CGEvent edges in the reserved VirtualMac. For each sequence it resets to old, puts AX focus on the sibling for pointer input or on Target for Space, posts down, waits for two separately observed revisions and posts up. The probe reads the app's own rendered counter by AX and then sends two fresh presses. A release is compared with the immediately preceding state in that sequence. Counts accumulate across cases within each launch. The probe checks the foreground PID and pointer window ownership. It does not call AXPress.

* Redraw keeps old on both intervening draws. Replacement keeps old on the middle draw and binds new before release.
* Interrupt withdraws click on the middle draw before restoring it as new. This differs from [full withdrawal](button-interrupt.md), which left no other binding.
* Repeat and repeat_gap add a Space down with the CGEvent autorepeat flag set just before the original release. Repeat_only marks the first down as a repeat, with no regular down. These synthetic key events probe repeat semantics. They do not measure hardware repeat timing.

## Scope and checks

In all 27 sequences the AX object remained equal and its bounds stayed fixed at 180 × 44 points. AXEnabled and AXPress availability both went away on the disabled revision and returned before up. Target retained focus for Space, including while disabled. Pointer input left Target unfocused. On enabled replacements, one new receipt arrived on up even though old was bound on down. The [revised policy](gesture-bindings.md) keeps the latest same-kind handler when the binding survives. It requires a continuous primary click binding even when some other gesture is still available.

This was one launch per build with nine sequences per launch and 222 state samples overall. These are functional observations. The guest ran real Moonframe with synthetic CGEvents. The repeat flag was recorded at posting, with the observable result checked in Luau. No internal NSEvent trace was captured. The fixed pointer never crossed the drag threshold, so this experiment covers an attached drag handler during a click. Drag initiation, motion and drop were outside its scope. Active drag payloads were tested separately in the headless study. No changes to shipping code, pins or the shared checkout's dependency sources were required.

The [session log](../scripts/explorer/raw/binding-window/session.log) records three connection resets during resume before the guest agent was ready. All three app runs then finished on their first attempt. Each run restored and checked the pointer, retained the same keyboard layout and left VoiceOver off. The [final hash check](../scripts/explorer/raw/binding-window/cleanup.log) matched the staged files and probe. The guest was cleaned, suspended and released. [Restaging](../scripts/explorer/raw/binding-window/restage.log) matched both GPUI source trees and all modified host files. Eight replay checks passed in place and after ZIP extraction. Altering the extracted CSV failed the byte comparison and checksum checks.

## Reproduction

The offline tests require only this study directory and its sibling raw directory in the same relative locations. The extraction test builds a minimal ZIP, runs the replay from the unpacked tree, then deliberately damages that copy of the CSV and requires both the reconstruction and manifest tests to fail.

```bash
p=scripts/explorer/binding-window
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
binding_check() {
    local name=$1
    shift
    /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$name" -- timeout 270 "$@"
}
binding_check replay python3 -B "$p/replay.py" -v
binding_check extract python3 -B "$p/extract.py"
```

Rebuilding on macOS requires the full checkout and locally available locked dependencies. The measured checkout was 3315d225 plus the existing uncommitted rounds. The earlier scratch cache was gone on the [first clone attempt](../scripts/explorer/raw/binding-window/clone.log). An APFS clone of target/debug from this worktree succeeded. Each offline debug build used no default features, markdown enabled, the same scratch app and the existing linker helper. Stock used the registry. Prior and revised each applied one independent diff at zero fuzz to a fresh source copy, [focus-policy](../scripts/explorer/focus-policy/gpui.patch) and [gesture-bindings](../scripts/explorer/gesture-bindings/gpui.patch) respectively. The source comparison covers every Rust file under GPUI src. Each patched tree differs in Div and its test module. The proof also checks the lockfile and identifies which Div source path occurs in each executable.

```bash
work=$(mktemp -d)
mkdir -p "$work/project/target"
binding_check clone cp -cR target/debug "$work/project/target/"
binding_check stage python3 -IB "$p/stage.py" "$work"
for arm in stock prior revised; do
    binding_check "$arm" bash "$p/build.sh" "$work" "$arm" || break
done
binding_check proof python3 -IB "$p/proof.py" "$work"
binding_check package python3 -IB "$p/guest.py" "$work"
binding_check swift swiftc -typecheck "$work/payload/main.swift"
```

Use only the authorized disposable moonframe-cast guest with an exclusive lease. Check availability, claim, start in the background and wait for its agent with the same wrapper. Keep existing permissions, VoiceOver, keyboard layout and audio unchanged. In the guest through wrapped Sheprd machine exec, verify the model, create a private directory with mktemp -d /tmp/voice.XXXXXXXX and obtain the en0 address and default gateway. Run the following transfer on the host with the guest-specific values.

```bash
binding_check send python3 -IB "$work/send.py" "$work/payload" "$folder" "$gateway" "$peer"
```

The guest-only commands below use the authenticated guest channel. Keep the output in the new scratch tree. The program itself refuses to run on a physical Mac.

```bash
s=/Applications/Sheprd.app/Contents/MacOS/sheprd
binding_check guest-compile "$s" machine exec moonframe-cast --timeout 85 --cwd "$folder" -- \
  /bin/bash -ec 'shasum -a 256 -c stage.sha256 && swiftc main.swift -o probe && shasum -a 256 probe'
binding_check guest-trials "$s" machine exec moonframe-cast --timeout 185 --cwd "$folder" -- \
  python3 -B run.py > "$work/guest.jsonl"
```

Verify all three rows, app hashes and restoration records before cleanup. Recheck the manifest and probe, clean only the staged files and probe and remove the now-empty directories. Suspend and release the guest.
