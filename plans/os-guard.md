# macOS guard and Japanese input

16 December 2026. Only a reserved disposable VirtualMac receives input.
[Staged probe](../scripts/explorer/os-guard/) ·
[Observations](../scripts/explorer/raw/os-guard/)

**An AX hit on either renderer can fall outside the clickable area.**
In [GPUI](../scripts/explorer/raw/os-guard/guard.jsonl#L1) and
[Rune](../scripts/explorer/raw/os-guard/guard-wait.jsonl), macOS reported
the lower Synchronize button at 160 × 28 points even though its parent
clips at 82. At x offsets 20.5 and 121 the AX element-at-position query
returned that exact button in both states. The first window sample at the
button midline showed a transition near the clip. At x = 81, 82 and 83 the
GPUI gray levels were 211, 238 and 255, Rune 168, 227 and 255. Both x = 121
samples matched the white background. This is a downsampled color check,
not a subpixel edge estimate.

Both buttons under test reported disabled with no AXPress, then enabled
with AXPress after Connect. macOS returned success for **both** attempts.
Only the enabled AXPress and the visible enabled pointer click advanced
the Luau counter. In order the receipts were Connect (0), press (1),
inside click (2) and upper namesake (102). No other receipt appeared.
Each renderer has one completed trial. A [first Rune launch](../scripts/explorer/raw/os-guard/guard.jsonl#L2)
stopped at the foreground check before input. The retry and all typing
trials waited four seconds at launch instead of two.

## Japanese composition

Each row is one fresh guest process. All times below are milliseconds
relative to the Space key-down post. Every run delivered exactly one
converted edit, 感じ, and every US control submitted that same value.

| Run | First Return | Second Return | Converted edit receipt | Japanese submit receipt | US submit receipt |
| --- | ---: | ---: | ---: | ---: | ---: |
| [GPUI quick](../scripts/explorer/raw/os-guard/quick.jsonl#L1) | 38.820 | 76.447 | 88.711 | None | 1706.735 |
| [Rune quick](../scripts/explorer/raw/os-guard/quick.jsonl#L2) | 40.514 | 75.891 | 84.807 | None | 1704.873 |
| [Rune paced](../scripts/explorer/raw/os-guard/paced.jsonl#L1) | 456.445 | 912.475 | 922.605 | None | 2539.882 |
| [GPUI paced](../scripts/explorer/raw/os-guard/paced.jsonl#L2) | 459.226 | 915.669 | 464.198 | 916.765 | 2552.900 |

The app was foreground at every key post. Immediately before and after
conversion the focused AX element was an AXWindow on GPUI and an
AXTextField on Rune. Rune reported two characters even before Space.
Both quick trials showed input-area changes during typing without
intermediate Luau edit receipts. After Space, the first change of at
least 40 pixels came at +106.940 ms on GPUI and +104.676 ms on Rune.
These observations do not distinguish candidate acceptance from a lost
Return. All four logs include an IMKCFRunLoopWakeUpReliable warning.
All input source and enabled-set restoration checks passed. The pointer
restore calls returned zero. The guest stage was removed and the VM
suspended and released.

## Method

The [stage generator](../scripts/explorer/os-guard/stage.py) keeps the two
Synchronize buttons and their guard from the
[shared fixture](../crates/moonframe-core/fixtures/guard-visibility.luau).
It appends a Connect button below the receipt label and sends the existing
Luau counter and online bit to a local process after each update. A
misrouted message or press on the upper namesake adds 100. A successful
guarded delivery adds one. The AX driver finds the lower of exactly two
nonoverlapping AXButtons with this title, independent of reported enabled
state. It asks macOS which element is at each point and also posts real
guest pointer events with picking off. The pointer uses offsets 20.5 and
121 from the left edge at mid-height. Both points are inside the requested
160 points. Only 20.5 is inside the 82-point parent. AXPress and each
pointer sequence are separated by at least 550 ms.

The [composition control](../scripts/explorer/native-acceptance/main.luau)
is the same focused Luau input used in [native acceptance](native-acceptance.md).
A and Delete test initial focus. The driver temporarily selects Japanese
Romaji input, types K A N J I, then posts Space and two Returns.
Quick requests 35 ms between these three keys. Paced requests 450 ms.
After restoring the original input source and enabled set it sends a US
Return as a separate control. Event times are epoch microseconds before
posting down and up. Luau timestamps come from the guest process provider,
so they include transport. A receipt in a key interval alone cannot identify
which key committed a candidate.

The [observer](../scripts/explorer/os-guard/observe.swift) filters to the
single synthetic app window. It requests one sample per logical point.
For guard runs, each first-frame row starts with window-relative y, then
RGB values at x = 12, 75, 80, 81, 82, 83, 121 and 172. Identical neighboring
lines share one entry. For typing, each change lists display microseconds,
changed pixel count, inclusive left, top, right, bottom and longest changed
horizontal run in the upper-left 180 × 120 region. The initial scan sets
the reference. Clock anchors bracket an epoch sample with monotonic times.
These observations cannot expose marked ranges, the separate candidate
panel, physical scanout or VoiceOver behavior.

## Reproduction

Use the [hashed release examples](../scripts/explorer/raw/os-guard/host.sha256) and toolbox from the matching
[launch study](launch-memory.md). Use a fresh private stage in a reserved
VirtualMac with preexisting AX, post-event and screen access, a US input
source and no other input. Never run the guest steps on the host.
The checks and commands below run through the Sheprd rail with a 270 s
timeout. Guest commands run inside `sheprd machine exec` with a shorter
timeout. Save outputs separately from the retained study.
[Stage hashes](../scripts/explorer/raw/os-guard/stage.sha256),
[guest versions and hashes](../scripts/explorer/raw/os-guard/guest.txt) and
[output hashes](../scripts/explorer/raw/os-guard/outputs.sha256) identify
the exact files. Two early agent polls preceded VM readiness and a
reservation query hit error 35. The first single-command payload transfer
failed with a broken pipe. Splitting its base64-encoded tarball into
3,600-character parts succeeded. These setup failures posted no input.

```sh
# On the host, assemble only the scripts and fixtures.
python3 -B scripts/explorer/os-guard/stage.py "$out"
# Copy that stage into the guest alongside gpui-parallel, rune-parallel and toolbox/.
# In the guest only
swiftc main.swift -o probe
swiftc -parse-as-library observe.swift -o observe
python3 -B run.py guard gpui rune > guard.jsonl 2> guard.log
# Inspect any failure before continuing. The recorded retry followed a foreground stop.
sed 's/time.sleep(2)/time.sleep(4)/' run.py > wait.py
python3 -B wait.py guard rune > guard-wait.jsonl 2> guard-wait.log
python3 -B wait.py quick gpui rune > quick.jsonl 2> quick.log
python3 -B wait.py paced rune gpui > paced.jsonl 2> paced.log
# After retrieving the recordings, on the host
python3 -B scripts/explorer/os-guard/replay.py "$recordings"
```
