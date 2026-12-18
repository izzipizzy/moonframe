# Inspect a different thread while writing a reply

On 17 December 2026, the headless Rune Live Studio example kept
**Map legend** open through inspection, rejection, approval and undo on
**Friday release**. The final draft read **Private map revision**. Removing
only the header click from the same input sequence opened Friday release
and displayed its empty composer instead.

![Friday release under inspection with Map legend open and its private draft still visible](../scripts/explorer/figures/unified-native/picked.png)

## One input sequence, two click meanings

The [script](../examples/live-studio/replay/unified.json) opens Inbox and
clicks the first row, then types “Private map”. The [header](../examples/live-studio/main.luau)
button at (1080, 30) uses `command = "inspect-layout"`. The team chose
this narrower command so the shell receives a checked target without a
general inspection report. The next click is on the second row's title
at (76, 241). Rune needs no confirmation key. The paired
[ordinary click](../scripts/explorer/figures/unified-native/ordinary.png)
omits only that button press. Both runs stop at the same virtual time.

| Virtual seconds | What the frame showed |
| --- | --- |
| [3.6](../scripts/explorer/figures/unified-native/open.png) and [4.8](../scripts/explorer/figures/unified-native/armed.png) | Map legend selected, draft visible, then the prompt to choose a row. |
| [6.8](../scripts/explorer/figures/unified-native/picked.png) | Inspector shows Friday release and the hidden 09:35. The chat identifies release. The reader shows Mira Chen and the map question. |
| [9.8](../scripts/explorer/figures/unified-native/why.png) | Why explains that 239 pt is below the 240 pt threshold. |
| [13.4](../scripts/explorer/figures/unified-native/preview.png) | Stack when narrow shows 09:35 below the proposed title. The original and live list still hide the time. |
| [16.6](../scripts/explorer/figures/unified-native/rejected.png) and [20.3](../scripts/explorer/figures/unified-native/fresh.png) | The transcript says Rejected. A second request opens a new review. |
| [25.0](../scripts/explorer/figures/unified-native/applied.png) | After approval, the live Friday release title and time have OCR centers at y = 266 and 290. |
| [27.8](../scripts/explorer/figures/unified-native/edited.png) | Typing “ revision” appends to the original draft. |
| [31.8](../scripts/explorer/figures/unified-native/inverse.png) | Review undo keeps the current stacked original and proposes hiding the time. |
| [37.2](../scripts/explorer/figures/unified-native/restored.png) | The transcript says Undone, the list matches the initial list, the inspected thread is Friday release and the open reply retains the edit. |

## What the checks establish

Each PNG is a separate `--snap` replay from startup to a named mark.
The last replay includes the complete sequence in one process. The
[driver](../examples/live-studio/replay/unified.py) gives each child
a private temporary directory and samples the generated
`components/message-line.luau` about every 10 ms from outside the app.
It records changes in SHA-256 and the corresponding source features.
Through rejection and the fresh preview it observed only the initial
source. The last run observed the hide rule (`35ad18d6…`), adaptive
column (`0e63d7c8…`) and exact original bytes by digest. Sampling can
miss short intermediate writes, and the snapshots cannot exclude a
transient between marks.

[Vision and Core Graphics](../examples/live-studio/replay/verify.swift)
read the 1280 × 840 offscreen images. The [verifier](../scripts/explorer/unified-native/replay.py)
checks recognized text within specific panes, the order of the two
labels, and SHA-256 of decoded RGBA regions. The reader body
(x 5, y 548, 225 × 115) matched at all eleven journey marks. The
composer interior (12, 669, 213 × 60) changed after typing and matched
through undo. The visible list (5, 144, 227 × 392) matched the open
frame through rejection, changed when stacking took effect and returned
to its initial digest on undo. The ordinary click changed all three.
These comparisons cover only those rectangles. Absence of the draft
in recognized inspector and chat text cannot prove transport privacy.

The [pilot](../scripts/explorer/raw/unified-native/pilot-runs.jsonl)
and [rebuild](../scripts/explorer/raw/unified-native/runs.jsonl) after
the fresh approval check produced [identical PNG bytes](../scripts/explorer/raw/unified-native/repeat.log)
for each of the twelve marks and controls. Each shared image is kept
once. [Pilot readback](../scripts/explorer/raw/unified-native/pilot-ocr.jsonl),
[final readback](../scripts/explorer/raw/unified-native/ocr.jsonl) and
[build hashes](../scripts/explorer/raw/unified-native/binaries.log) accompany
the [check log](../scripts/explorer/raw/unified-native/replay.log).

Earlier [setup](../scripts/explorer/figures/unified-native/baseline.png)
and [ordinary opening](../scripts/explorer/figures/unified-native/baseline-open.png)
used the previous header. With the new shell still using the general
inspect command and the original Rune binary, the same label gave
[No layout found](../scripts/explorer/figures/unified-native/no-target.png).
The [first driver attempt](../scripts/explorer/raw/unified-native/negative.log)
failed before launch because a default click has no type key. The
parser now checks for an optional mark. Baseline debug logs include
a [poll warning](../scripts/explorer/raw/unified-native/baseline.log).
The capture delay and forced frames support worker delivery. They give
no interactive speed, idle, presentation or physical input measurement.
All decisions and text were scripted, with local rules and synthetic
data. There was no external model, VM, desktop session or human review.

## Reproduce

Run the offline check from the checkout or the extracted study kit.
It verifies the archived inputs, results, PNG hashes and saved readbacks.
Recomputing the readbacks requires macOS with Vision.

```sh
python3 -B scripts/explorer/unified-native/replay.py
```

For fresh evidence on a Mac with headless GPU support, run from the
checkout. Use a new output folder. Copy the Rune binary immediately
because the GPUI build shares the example filename.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
unset MOONFRAME_STUDIO_MODEL
out=$(mktemp -d)
driver=examples/live-studio/replay/unified.py
cargo build --locked --offline -j2 -p moonframe-rune --example live_studio
cp target/debug/examples/live_studio "$out/rune"
python3 -B "$driver" capture "$out/rune" "$out/run"
python3 -B "$driver" read "$out/run"
python3 -B "$driver" check "$out/run"
```

To inspect one stop independently, pass its virtual time to Rune.

```sh
MOONFRAME_CAPTURE_DELAY=100 "$out/rune" --no-user --snap "$out/undo.png" \
  --size 1280x840 --scale 1 --script examples/live-studio/replay/unified.json --at 37.2
```

The capture runs on a virtual clock, while provider replies and source
reloads use wall time. Inspect failed frames and logs if the host cannot
keep up. Font or Vision changes can also affect readback.
