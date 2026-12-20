# Undo the layout change and keep the work

On 17 December 2026 the [opening story](../docs/philosophy.md) passed in
both native test environments. A 239-point pane changed from hiding file
sizes to showing them. The operator opened two folders and selected
`docs/notes.txt`. A fresh review restored the original source byte for
byte. Both folders remained open, the selection survived, and Down still
moved the cursor in the focused filter.

## What runs

The [GPUI](../crates/moonframe/src/e2e/explorer/vision.rs) and
[Rune](../crates/moonframe-rune/src/tests/explorer/vision.rs) windows use
the [same test operator](../crates/moonframe/src/e2e/files_vision.rs),
a disposable copy of the shipped Explorer, the real file icon component,
a fixed-width mount and synthetic directory data. Both run the native
event path and OS source watcher. The window is headless. The receipt
records an observed draw and explicitly leaves screen presentation unknown.

1. Focus the filter, select `main.rs` and pick its name through Inspect
   Element. The row retains the [actual predicate](vision-why.md) when
   the label is absent. Ordinary native inspection can also explain a
   current public decision without a connected agent. The previous hit
   expires on redraw and an unrelated mod gets no private context.
2. The host grants read and inspection for the selected owner and a
   [finite layout change](vision-edit.md). The [client](vision-client.md)
   receives only its private connection and the requested description
   “Show file sizes from 220 points”. It learns the target from discovery.
   Exact public descriptions select among authorized choices. No source,
   path to the program, prepared patch or publication authority travels to
   the client. Public action IDs here use synthetic file paths. Real hosts
   must treat the choice to share those IDs separately from inspection.
3. A worker replays the original and candidate with current inputs. A
   scripted host checks the candidate, explicitly approves it, verifies
   the write and observes the live 12 KB label. Discovery and requesting
   the change alone do not trigger a redraw.
4. Open `docs` and `tests`, select the text file, then pick `main.rs`
   again. The new client sees 239 ≥ 220. The host checks the inverse
   against these newer inputs and separately approves. Both hosts check
   the two child labels, hidden size, selected path and focus after reload.

The same public client applies and reverses a label change on a Luau job
card. A separate provider test raises the minimum for a deadline in a
second module. The latter stops at preview. Neither requires an Explorer
branch in the client.

## Evidence and limits

[GPUI](../scripts/explorer/raw/vision/GPUI.log) and
[Rune](../scripts/explorer/raw/vision/Rune.log) each record one final
debug apply and undo. The [stage CSV](../scripts/explorer/raw/vision/stages.csv)
isolates client discovery. Subsequent times are cumulative from the start
of host review and include worker scheduling. The final observation also
includes filesystem watcher delay and test-driven settling. These are
functional traces with concurrent builds, unsuitable for ranking hosts.
See the [paired release measurements](vision-why.md#release-cost-on-17-december-2026)
for incremental Luau and inspection cost.

The [pilots](../scripts/explorer/raw/vision/pilots.log) retain failed and
intermediate runs. The first fixture violated the provider's folders-first
ordering. Ordinary row clicks moved focus on both hosts. A Markdown file
attempted to launch the absent editor. The final scenario uses a plain
text file and navigates from the filter. On GPUI, grouped simulated
keystrokes left the folders closed before undo. Individual key-down
events with settling preserved each intermediate transition.

This covers an opt-in threshold edit on the base module and one mount.
The host trusts the full baseline and approves the effect on future uses.
General structural editing, automatic discovery of arbitrary expressions,
actual human review and display presentation remain open.

## Reproduce

Use the repository toolchain on macOS or Linux. The test waits for the
worker and the watcher. The application needs no idle polling.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked --offline -p moonframe --no-default-features --features markdown,alacritty,docs,messaging,studio --lib -- explorer::vision --test-threads=1 --nocapture
cargo test --locked --offline -p moonframe-rune --lib -- explorer::vision --test-threads=1 --nocapture
cargo test --locked --offline -p moonframe-core --lib -- pick_report::tests
cargo test --locked --offline -p moonframe-providers --lib -- window_agent::tests::threshold
python3 -B scripts/explorer/vision/replay.py
```

Keep the lines starting at `vision_` in each native test output. The
offline script validates the two journeys, the job-card receipts and the
paired release sample order. Its `--csv` option regenerates the stage table.
