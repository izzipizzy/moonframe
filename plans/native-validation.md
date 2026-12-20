# Patched macOS accessibility and composition

16 December 2026 · VirtualMac2,1 · macOS 27.2 (26B123) · [Raw evidence](../scripts/explorer/raw/native-validation/) · [Offline replay](../scripts/explorer/raw/native-validation/final-replay.log)

**Both patches matched the visible button on macOS.** In the [archived controls](../scripts/explorer/raw/native-validation/original.jsonl), the lower Synchronize AXButton measured 160 × 28 points. With the patches it measured 82 × 28 in both states. One fresh guard launch per binary, four total. Each row below held with the button disabled and enabled. The result is the deepest AX role, with the button ancestor checked for text.

| Build | 20.5 pt | 81 pt | 83 pt | 121 pt |
| --- | --- | --- | --- | --- |
| GPUI archived | Button | Button | Button | Button |
| [GPUI patched](../scripts/explorer/raw/native-validation/gpui.jsonl) | Button | Button | Group | Group |
| Rune archived | Button | Static text | Static text | Button |
| [Rune patched](../scripts/explorer/raw/native-validation/rune.jsonl) | Button | Static text | Group | Group |

The label explains why Rune needs both parts of the patch. The group hits at 83 and 121 were outside the guarded button. The eight sampled RGB values along the disabled button midline were identical within each renderer pair. AXPress was absent while disabled and present when enabled. macOS returned success for both attempts. Only Connect (0), enabled AXPress (1), enabled inside click (2) and the upper namesake (102) produced receipts. No outside click did. This supports upstreaming the scoped fixes with regression cases for these points.

## Where Return goes

On both patched hosts **the first Japanese Return left the marked range at 0..2 and the second cleared it**. All four patched launches delivered one 感じ edit and exactly one submit after the separate US Return. GPUI’s native input context reported handling both Japanese Returns and inserted two UTF-16 units during the second. Rune got empty preedit and a six-byte commit during the second, followed by a key release. The first pressed Enter to reach Rune’s window was the US control. This evidence gives no reason to synthesize a submit on IME commit.

Times are milliseconds after Space was posted. Return times refer to entry to the application’s event dispatch. Each cell represents one launch, with no latency comparison intended.

| Patched host | Return 1 | Return 2 | Insert or commit | Edit receipt | US submit receipt |
| --- | ---: | ---: | ---: | ---: | ---: |
| GPUI quick | 58.588 | 80.206 | 88.497 | 88.531 | 1709.236 |
| GPUI paced | 471.452 | 913.205 | 925.570 | 925.666 | 2557.084 |
| Rune quick | 48.963 | 82.286 | 88.819 | 94.712 | 1706.717 |
| Rune paced | 459.647 | 916.205 | 922.814 | 929.908 | 2544.953 |

The archived [quick controls](../scripts/explorer/raw/native-validation/original-quick.jsonl) and [paced retries](../scripts/explorer/raw/native-validation/paced-retry.jsonl) also kept the mark through the first Return and cleared it on the second. The [initial paced pair](../scripts/explorer/raw/native-validation/original-paced.jsonl) produced Roman edits despite Japanese source selection, with no marked range. GPUI’s screen observer also failed the single-window check (status 3). The initial replay stopped there. We repeated both paced controls in reverse order and retained all observations, including the failures. The cause of that failed conversion is unknown. IMK warnings and Rune ICU4X warnings are counted in the traces. All ten typing launches restored the initial source and enabled set. Pointer restoration succeeded in all four guard launches. The private guest stage was removed and the VM confirmed suspended and released.

## Build and evidence

[Source hashes](../scripts/explorer/raw/native-validation/sources.log) · [Guest tools](../scripts/explorer/raw/native-validation/guest.log) · [Patched executables](../scripts/explorer/raw/native-validation/candidates.sha256) · [Harness and archived controls](../scripts/explorer/raw/native-validation/stage-final.log)

Two Rune release attempts timed out at 270 seconds in final optimization. Apple’s linker rejected cached bitcode when LTO was disabled. The [diagnostic](../scripts/explorer/raw/native-validation/build-rune-no-lto.log.gz) is compressed. The lead supplied a [debug Rune example](../scripts/explorer/raw/native-validation/build-rune-debug.log) built with the identical patched dependency. A GPUI invocation initially misplaced the jobs flag. The [successful release build](../scripts/explorer/raw/native-validation/build-gpui-fast.log) used optimization level 1 on four GPUI packages and 0 on the final example. Cargo warned about Rune’s procwatch path identity. The first guest agent poll arrived before startup completed. All runs used local scratch source copies. Host paths in retained logs were replaced with placeholders.

## Method and limits

All input went to private synthetic examples in the reserved moonframe-cast VirtualMac. The [stage generator](../scripts/explorer/native-validation/stage.py) extends the [original os-guard probe](os-guard.md) in a disposable directory. It retains the two duplicate Synchronize buttons, Connect, Luau receipt counters, 20.5 and 121 point pointer controls and ScreenCaptureKit scan. Additional AX-only observations at x = 81 and 83 follow the deepest element’s parent chain to the lower button. This catches a clipped Rune label even if the button itself is no longer the direct hit. Positions are relative to the left edge, at the vertical midpoint.

The controls are the archived [os-guard binaries](../scripts/explorer/raw/os-guard/host.sha256). The new binaries use the later working tree, the [two scratch patches](native-boundaries.md), event-only trace sites and different final compiler settings. These are behavioral checks on one fixture, with no performance inference or general claim about scrolling, transforms, obscured elements, keyboard focus traversal or VoiceOver. The earlier headless test held the build constant while switching geometry policy.

The typing probe uses K A N J I, Space, two Japanese Returns and a US Return after restoring the initial source and enabled set. The requested Space to Return and Return to Return gaps are 35 ms (quick) or 450 ms (paced). Guest-only [instrumentation](../scripts/explorer/native-validation/Return.m) brackets the synthetic app’s dispatch of each physical Return, querying its first responder’s marked range before and after. The four recorded values are Return number, whether the responder implements markedRange, offset (−1 for absent) and length. No candidate text is read. A [renderer trace](../scripts/explorer/native-validation/trace.py) records GPUI’s macOS callbacks with UTF-16 lengths, or Rune’s incoming winit IME events with UTF-8 lengths, physical Enter delivery and editor composition state. A Return at the app boundary alone does not prove the editor received a separate key. Tracing itself can affect ordering. All event timestamps are epoch microseconds on the same guest. The replay subtracts the Space key-down post time. Luau receipts include process transport.

## Reproduction

Run from a matching checkout with cached dependencies and the archived launch-memory controls. Only the offline replay needs the retained data. All host checks and guest invocations use the Sheprd rail and a 270 s timeout. Use a private, already authorized disposable VirtualMac with a US input source for every guest step. Never run the examples or post input on the host.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
rail() { /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- timeout 270 "${@:2}"; }
s=scripts/explorer/native-validation
base=$(mktemp -d)/build
rail stage bash "$s/build.sh" "$base" stage
for engine in rune gpui; do
  rail trace python3 -B "$s/trace.py" "$base" "$engine"
done
rail gpui bash "$s/build.sh" "$base" gpui
rail rune bash "$s/build.sh" "$base" rune-debug
rail inputs python3 -B "$s/sources.py" "$base"
rail payload python3 -B "$s/stage.py" "$base/stage" > "$base/stage.sha256"
# Transfer the stage contents, manifest and both *-parallel binaries to one fresh guest directory.
# Guest only, via rail-wrapped sheprd machine exec with a shorter timeout
shasum -a 256 -c stage.sha256
bash guest.sh
ORIGINAL=1 python3 -B run.py guard gpui rune > original.jsonl
ORIGINAL=1 python3 -B run.py quick gpui rune > original-quick.jsonl
ORIGINAL=1 python3 -B run.py paced rune gpui > original-paced.jsonl
for engine in gpui rune; do
  for mode in guard quick paced; do
    python3 -B run.py "$mode" "$engine" >> "$engine.jsonl"
  done
done
ORIGINAL=1 python3 -B run.py paced gpui rune > paced-retry.jsonl
# On host, replay the retained results
rail replay python3 -B "$s/replay.py" scripts/explorer/raw/native-validation
```

