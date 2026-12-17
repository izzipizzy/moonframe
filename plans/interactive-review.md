# Interactive Cairn palette review

A trusted operator can preview, decline, apply and undo one wording change
while a Luau window stays open. The decision surface is the terminal that
launched the example. The GPUI and Rune entry points use the same controller.
The example creates a private temporary project before the event loop starts.
It embeds Cairn's palette mod, style and the shipped command-palette component.
A small instruction screen replaces the rest of Cairn. Session and workbench
commands have no receivers here. No existing project or saved profile is edited.

## Try it

From a trusted terminal with a display, run **one** of these commands. Both
packages name the example `cairn_review`, so select the package explicitly.

```sh
cargo run --locked --offline -p moonframe --no-default-features --features markdown,alacritty,docs,messaging,studio --example cairn_review -- --no-user
cargo run --locked --offline -p moonframe-rune --example cairn_review -- --no-user
```

Open Commands with Cmd+Shift+P on macOS or Ctrl+Shift+P elsewhere. Type
`zzq` in the palette. The following sequence assumes a new launch. Use the
ID the terminal actually prints and wait for each response.

1. Enter `preview` in the terminal. Read the proposed change from “No matching
   commands” to “No commands found”. Enter `decline 1`. The label stays put.
2. Enter `preview`, append `x` to the palette query, then enter `approve 2`.
   The changed query invalidates that preview. A second approval is rejected.
3. Enter `preview`, then `approve 3`. After the window reloads, enter `status`.
   Look for `loaded applied` and inspect the changed label in the window.
4. Type `-more` into the still-open palette. Enter `undo` to preview the reverse
   change using this new state. Approve its own ID with `approve 4`. Check
   `status` again after reload. The original label and latest query should coexist.

## What runs where

- `window_agent/host.rs` binds the trusted Rust host to the existing window
  wake queue. It exposes no client, picker, new wire method or Luau capability.
  `proposal/module.rs` keeps the exact owned captures, inputs and replay ticket
  across event-loop turns. The live VMs stay with the window.
- `crates/moonframe/examples/cairn_review/console.rs` reads trusted stdin on
  a dedicated thread. One request at a time enters a one-slot channel. Its
  wake asks the window to snapshot the parent and mounted child. The terminal
  worker replays the baseline and candidate, requiring an identical parent
  and exactly one text change in the child. A second wake returns the result
  for live validation. The window uses nonblocking receive and reply, with
  no review timer, retry loop, thread join or file access. The existing
  renderer watcher handles reload separately.
- The source is embedded and the literal must occur once. Operators cannot
  supply source, paths, replacement strings or grants. Approval consumes its
  ID, reads the disk baseline on the worker and rechecks the path, exact
  consumers and captured state on the window. The source worker independently
  validates publication. Only a successful receipt yields `written`.
  `status` checks loaded bytes and consumers on request. It can report
  `reload unverified` before the watcher has caught up. It makes no display
  claim. Undo requires another replay and decision.
- Stdin is trusted, including any redirected input. This is a developer
  example, without authentication, a remote decision channel or a durable
  undo history. Closing stdin prevents new approvals. The original sources
  remain intact even if an interrupted process leaves a temporary directory.

## Scripted results

On 2026-12-16, three debug lib-test processes per renderer passed. Each
Unix test used a private stream pair to drive the actual terminal loop.
The harness opened the palette once with a shell message, then sent text to
the real focused editor. It refused premature undo, preview without an empty
result, a wrong ID, and a repeated stale ID. It checked exact disk bytes
after decline, stale approval, publication, undo preview and reverse publication.
Both full watcher reloads preserved the open parent, child query and native
focus. The four recorded draws showed the original, original, changed and
original labels with query lengths 3, 4, 4 and 9. The verifier checks unique
label observations from the tests, positive clipped bounds inside 1760×1080
and increasing draw counters. GPUI uses inspector recording after reload.
Rune checks non-exiting visible elements and consumes the prescribed wakes,
including the separate completion wake. These are scripted test-window
observations. They do not establish presentation latency or human approval.

| Host | Ready, 12 replies, median and range in µs | Written, 6 replies, median and range in µs |
| --- | ---: | ---: |
| GPUI | 3310 (2963–3958) | 1060.5 (940–1173) |
| Rune | 3284.5 (2851–3736) | 1020.5 (937–1213) |

Each time runs from sending the command through receiving its terminal reply,
including scheduling. Ready pools three successful forward previews and one
reverse preview per journey. Written pools both writes and ends before the
watcher check. Runs could overlap on the shared machine. This small fixture
and sample cannot establish frame cost or speedup against the earlier study.
The first GPUI pilot incorrectly expected the inspector counter to advance
while recording was disabled. The fixed check uses a subsequent recorded draw.
See [pilot notes](../scripts/explorer/raw/interactive-review/pilots.md) for
the retained failures, including missing panes in the first example builds.

## Reproduce

All measured builds used `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0`.
The examples were built with the launch commands above using `build` in
place of `run` and omitting the trailing `-- --no-user`. Both passed
`--no-user --check`. That check alone missed the initial unmounted panes.
The lib-test builds used the following commands on the shared 3315d225
checkout with prior local work. Use the executable paths Cargo prints.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked --offline -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging,studio --no-run
cargo test --locked --offline -p moonframe-rune --lib --no-run
# Set GPUI and RUNE to the respective lib-test executable paths.
D=$(mktemp -d)
S=scripts/explorer/interactive-review
python3 -B "$S/record.py" gpui "$GPUI" "$D/gpui-1.json" --snapshot "$D/sources.json.gz"
python3 -B "$S/record.py" rune "$RUNE" "$D/rune-1.json"
for i in 2 3; do
    python3 -B "$S/record.py" gpui "$GPUI" "$D/gpui-$i.json"
    python3 -B "$S/record.py" rune "$RUNE" "$D/rune-$i.json"
done
python3 -B "$S/verify.py" --directory "$D"
```

Offline checks for the saved study use `python3 -B scripts/explorer/interactive-review/verify.py`
or append `--snapshot` to check the historical inputs independently of later
source edits. The records include the binary SHA-256, relevant input hashes,
full test output and process time. The snapshot covers selected source files,
not the entire build environment. The earlier worker study still verifies with
its own `--snapshot scripts/explorer/raw/worker-review/sources.json.gz`.
