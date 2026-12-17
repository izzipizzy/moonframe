# VoiceOver after scrolling

16 December 2026 · macOS 27.2 (26B123), VirtualMac2,1 at 2× · [Probes](../scripts/explorer/native-voice/) · [Raw observations](../scripts/explorer/raw/native-voice/) · [Replay summary](../scripts/explorer/raw/native-voice/summary.json)

**Rune activated a fully hidden row through real VoiceOver.** After routing to First and scrolling it out of view, pressing VO-Space again delivered First in Rune. GPUI delivered nothing. The same point now hit Third on both. Routing the VoiceOver cursor to that point again and pressing VO-Space delivered Third on both. One completed keyboard sequence per patched renderer with modifier transitions. This is a reproducible case, with no estimate of frequency.

## Evidence

The [synthetic Luau shell](../scripts/explorer/native-voice/main.luau) gives each button a different receipt. A 160-point Target shows its leftmost 48 points beside Neighbor. The 48-point viewport below contains four 32-point buttons. A downward wheel moves it to its end. In both renderers the stream of messages comes from the real update function via a process provider restricted to those six names.

| Input | GPUI receipt | Rune receipt |
| --- | --- | --- |
| VO routing and Space on Target with VoiceOver off | none | none |
| VO routing and Space on Target, Neighbor, First | Target, Neighbor, First | Target, Neighbor, First |
| Wheel, then VO-Space without rerouting | none | **First** |
| Route again over the feed and press VO-Space | Third | Third |
| VO-Right then VO-Space, three times | Fourth, Fourth, Fourth | Fourth, none, none |
| AXPress on Target, pointer on Target, pointer on Neighbor | Target, Target, Neighbor | Target, Target, Neighbor |
| AXPress on partly visible Second | Second | Second |
| Wheel, then AXPress on retained First | none | **First** |
| AXPress on newly enumerated First | none | absent from enumeration |
| AXPress on newly enumerated Second | none | **Second** |
| Final pointer control on Target | Target | Target |

[Keyboard trials](../scripts/explorer/raw/native-voice/vo3.log) used guest CGEvents, separate Control, Option and Shift transitions, [VO-Shift-Fn-F5 to route to the pointer](https://support.apple.com/guide/voiceover/navigation-commands-cpvokys04/10/mac/27) and VO-Space. They performed no direct AXPress. The foreground test app, AppKit VoiceOver flag and running VoiceOver process were checked at activation and routing checkpoints. The script took AX snapshots after scrolling and after stationary activation. The scrolling geometry remained unchanged. There is no independent cursor identity or spoken output recording. The message identifies what the application handled.

[Separate AX and pointer controls](../scripts/explorer/raw/native-voice/ax3.log) kept the original First element across the wheel, then also tested fresh elements. All explicit AXPress calls returned success, even those without delivery. GPUI still advertised Press on zero-height rows. Rune no longer enumerated First. Rune’s Second reported y = 80…112 with the feed starting at y = 128, wholly outside. At y = 140 the hit was Third before and after hidden-row activation. Before the wheel, a point inside the visible half of Second hit Second, while a point below the viewport hit no named button. The clip fixes work for these point queries. The separate retained action path can still deliver. A missing receipt means none in the recorded interval. The [replay](../scripts/explorer/native-voice/replay.py) associates receipts with the preceding input and checks the observed separation, order, visibility and guard conditions on the probes. This fixture uses enabled buttons only.

## Proposed policy

* Keep offscreen items discoverable for navigation. On a fully clipped target, offer scroll-to-visible or focus and withhold Press. If a stale request arrives, reveal the same identity without dispatching an application message. Require another activation once visible. Give feedback when the item disappeared or became unavailable.
* Resolve against the current mounted identity and action guard again at dispatch. For partial visibility, activate the named control directly or use a verified visible intersection for pointer fallback. Never redirect a retained request to the button now beneath the old center.
* Apply the check in the renderer’s action handler as well as any advertised actions. Rune’s viewport-only deltas can leave row handles alive, so avoid rebuilding every row on each scroll. GPUI’s fallback already skipped these empty rectangles. Explicit listeners still need coverage. Test reveal, re-press, disabled, reordered and removed targets on both hosts before adopting this policy.

## Procedure and limits

Only the reserved moonframe-cast guest received events. No permission changes, input-source changes or audio capture. VoiceOver was initially off. The driver used [Command-F5 and Return in Apple’s welcome dialog](https://support.apple.com/guide/voiceover/turn-voiceover-on-or-off-vo2682/10/mac/27) without suppressing future welcomes. The process can briefly outlive the AppKit enabled flag. [A fresh final check](../scripts/explorer/raw/native-voice/end-state.log) confirmed both were off. Pointer restoration returned success. The private guest folder was deleted and the guest suspended and released.

Both debug examples use the current shared checkout based on 3315d225. Disposable dependencies received the [revised GPUI patch](../scripts/explorer/native-geometry/gpui.patch), or the [previous Rune patch](../scripts/explorer/native-boundaries/rune.patch), [affine experiment](../scripts/explorer/native-geometry/affine.patch) and [consumer patch](../scripts/explorer/native-geometry/consumer.patch). The [four patched file hashes](../scripts/explorer/raw/native-voice/build-stage.log) match [native-geometry](../scripts/explorer/raw/native-geometry/verified.log). Cargo warned about Rune’s procwatch path identity. The window was axis-aligned. No new rotated-window, stock-binary or performance comparison. The [previous headless study](native-geometry.md) holds its builds constant across policies.

Retained pilots and failures include the early guest poll before resume, the first [Rune pointer attempt](../scripts/explorer/raw/native-voice/ax.log) at title-bar height that lost ownership and exited, and the [spaced retry](../scripts/explorer/raw/native-voice/ax2.log) adding 96 points above the controls. The [initial VoiceOver attempt](../scripts/explorer/raw/native-voice/vo.log) reached Quick Start late. The welcome panel’s Turn Off VoiceOver action returned −25204 as it disappeared. A [fresh state read](../scripts/explorer/raw/native-voice/welcome-reset.log) confirmed restoration. The [flag-only attempt](../scripts/explorer/raw/native-voice/vo2.log) had a live VoiceOver process but no receipts. The final script added explicit modifier transitions, startup settling and three navigation steps. Their individual effects were not isolated. A long inline transfer broke its pipe and was replaced by the checked payload transfer. The [initial replay](../scripts/explorer/raw/native-voice/initial-replay.log) expected the vanished button’s title. The revised check uses observed state before and after restoration.

## Reproduce

From the repository root, only the first check needs to run for offline verification. The build and staging steps require cached pinned sources. Use a new private directory. The generator takes the common Swift AX helpers from os-guard. The successful AX control used `flag-only.swift` and the keyboard trial used `probe.swift`. Both share the AX routine. The commands below stage the latter for both. The two probe hashes and original stages are retained separately.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
voice_check() { /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- timeout 270 "${@:2}"; }
p=scripts/explorer/native-voice
voice_check replay python3 -B "$p/replay.py"
out=$(mktemp -d)
for task in stage gpui rune; do voice_check "$task" bash "$p/build.sh" "$out" "$task" || break; done
voice_check stage-guest python3 -B "$p/stage.py" "$out/guest" > "$out/stage.sha256"
cp "$out/stage.sha256" "$out/guest/"
```

Reserve and background-start only the authorized disposable guest. Wait for the guest agent and verify existing AX and input access. Via the same wrapper and `sheprd machine exec moonframe-cast --timeout 105 -- /bin/bash -ec`, create a fresh `mktemp -d /tmp/voice.XXXXXXXX` and read its bridge gateway and en0 address. Run `voice_check send python3 -B "$p/transfer.py" "$out/guest" "$folder" "$bridge" "$peer"` on the host. In that guest folder only, through separate wrapped machine exec calls, run the following.

```sh
shasum -a 256 -c stage.sha256 && swiftc main.swift -o probe && ./probe 0 state
python3 -B run.py ax gpui rune
python3 -B run.py vo gpui rune
./probe 0 state
```

Use an initially off guest to reproduce the off control. If startup stalls in Quick Start, choose Turn Off VoiceOver in that panel and verify the initial state again before continuing. Confirm restoration, remove only this private directory, suspend and release. For raw JSONL from fresh runs, `results.py` accepts file paths and emits one summary per launch.
