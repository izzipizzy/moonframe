# Editing a running palette with the keyboard still in it

16 December 2026 · [GPUI trace](../scripts/explorer/raw/desktop-review/gpui.json) ·
[Rune trace](../scripts/explorer/raw/desktop-review/rune.json) ·
[Command timings](../scripts/explorer/desktop-review/commands.csv) ·
[Offline verification](../scripts/explorer/desktop-review/replay.py)

The [interactive example](interactive-review.md) mounts the shipped Cairn
palette in a temporary project. The launcher offers one fixed, reversible
edit. A separate terminal owns the decision. The Luau app under review
cannot approve its own edits. The [guest driver](../scripts/explorer/desktop-review/run.py)
played the role of the operator in this experiment. No person evaluated
the proposed change.

## What appeared in the window

One fresh process per host on a reserved macOS 27.2 VirtualMac, debug
examples, no user profile. Each link below opens a PNG of just that
process's window. These were captured in order with no click or refocus
between the keyboard shortcut and the final letter.

| Observation | GPUI | Rune |
| --- | --- | --- |
| Instructions in the new shell | [Window](../scripts/explorer/figures/desktop-review/gpui-instructions.png) | [Window](../scripts/explorer/figures/desktop-review/rune-instructions.png) |
| Open with Cmd Shift P and type `exp` | [Original](../scripts/explorer/figures/desktop-review/gpui-initial.png) | [Original](../scripts/explorer/figures/desktop-review/rune-initial.png) |
| Decline 1, preview 2, type `o` | [expo](../scripts/explorer/figures/desktop-review/gpui-stale.png) | [expo](../scripts/explorer/figures/desktop-review/rune-stale.png) |
| Reject stale 2, approve fresh 3, check reload, type `rt` | [export](../scripts/explorer/figures/desktop-review/gpui-applied.png) | [export](../scripts/explorer/figures/desktop-review/rune-applied.png) |
| Preview undo, approve 4, check reload, type `s` | [exports](../scripts/explorer/figures/desktop-review/gpui-restored.png) | [exports](../scripts/explorer/figures/desktop-review/rune-restored.png) |

On both hosts the empty message changed from “No matching commands” to
“No commands found” and back. The status reply checks loaded source.
The subsequent screenshot separately shows the label and accumulated
query. Neither observation rules out a transient focus loss or flicker.
GPUI's guest window includes a light title bar. The status bar says
“Starting…” because this isolated example does not run a coding agent.

The command CSV measures the guest driver's monotonic time from writing
a command through reading its response. The three forward previews took
7.856, 5.067 and 4.521 ms on GPUI and 8.037, 4.004 and 4.818 ms on Rune.
The driver intentionally waited one second before asking about each
reload. The write receipt precedes that delay. Neither interval measures
the time to display the edit. Keep these process observations distinct
from the paired worker and test-window studies.

## Failures worth keeping

* GPUI rejected `--foreground` at startup. The final example accepts
  `--no-user` without that option. See [the failed launch](../scripts/explorer/raw/desktop-review/gpui0.json).
* Both first attempts with `rev` matched two commands. The proposed text
  was absent from the current draw, so both refused to preview it.
  [GPUI](../scripts/explorer/figures/desktop-review/gpui1-initial.png)
  and [Rune](../scripts/explorer/figures/desktop-review/rune1-initial.png)
  also showed three missing modules behind the palette.
* Using `exp` exercised the full flow on both pilots, but
  [the incomplete shell](../scripts/explorer/figures/desktop-review/gpui2-applied.png)
  still showed errors. The final example uses a dedicated shell with
  instructions and no mounts for absent panels. The pilot suffixes
  0, 1 and 2 distinguish these records from the final two runs.
  The [raw directory](../scripts/explorer/raw/desktop-review/) includes
  compressed stderr, launcher and binary hashes. Rune warned that another
  Rune app owned the native menu. The keyboard shortcut still worked.

## Reproduction

Use the [example builds](interactive-review.md) and the same private
virtual machine setup as [native validation](native-validation.md).
In a new empty directory inside the reserved guest place both executables
as `cairn-gpui` and `cairn-rune` alongside the [observer](../scripts/explorer/desktop-review/observe.swift)
and driver. The observer requires a VirtualMac, an authorized screen
capture and event posting environment, a US keyboard and the exact
review process in front. Capture uses a single-window filter. Use fresh
output directories. Each process has a private temporary and cache root.

```sh
swiftc -parse-as-library observe.swift -o observe
shasum -a 256 run.py observe.swift observe cairn-gpui cairn-rune
python3 -B run.py gpui gpui
python3 -B run.py rune rune
```

Each output directory contains trace.json, stderr.log and the PNGs.
For retention the directory name became the trace stem and screenshot
prefix. The original PNG bytes and receipts are unchanged. From the
repository root, or an extracted evidence bundle, run
`python3 -B scripts/explorer/desktop-review/replay.py` to regenerate
the CSV. Replay checks the event order, edit direction, stale refusal,
reload responses and image hashes. It does not read the text in the PNGs.
