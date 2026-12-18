# Opt-in palette commands

The [demo](../app/components/demos/command-palette.luau#L15) offers two
public targets on its child instance. The other seven commands remain
local. The demo records the chosen id and closes. It performs no reload
or theme change.

```luau
local command_palette = use "command-palette"
command_palette {
    id = "demo", open = true, dismiss = "close",
    commands = {
        { id = "theme", label = "Toggle light and dark", action = "demo.choose" },
        { id = "reload", label = "Reload window", action = "demo.choose",
          disabled = true, disabled_reason = "Save changes first" },
    },
}
```

Omit `action` to keep a command private. Only publish stable ids safe
for operating clients. The [declaration](../app/components/command-palette.luau#L162)
reports `available` or `unavailable` and the effect `send`. A nonempty
`disabled_reason` replaces detail while disabled in [all four looks](../app/components/command-palette.luau#L381).
The action catalog omits this text. Authorized view inspection can
still see visible text.

A click and a semantic invocation send the same local target. Return
adds the drawn target to the input submission. For the filtered example
the field delivers `{ msg = "run", action = "demo.choose", id = "theme", value = "toggle" }`.
The [update](../app/components/command-palette.luau#L279) checks the open
palette, current matches and availability. Return also checks the
current query and cursor. A keyboard choice follows its id and action
across reorder. If it disappears, navigation or a new query can choose
again. The parent receives one `{ run = "theme" }` or the same id under
its custom `event` key. Since the parent gets only the id, a duplicate
anywhere in the commands blocks that id, even if filtered out or private.
The host checks semantic revisions. A queued click for an unchanged
logical target still works across reorder. Reusing the same id and action
for a different object would make the objects indistinguishable.

## Verification

Strict Luau analysis passed on both files. Five [core integration tests](../crates/moonframe-core/tests/command_palette.rs#L162)
passed with the shipped demo and real Luau parents, including one that
counts receipts and stays open. They drive the field, click, semantic dispatch
and stale messages through the workspace. They check Escape, wrapping,
Return, query and selection changes, reorder, disabled or withdrawn
targets, private picks, duplicate ids, reason text, empty and absent reason
fallbacks and catalog privacy.
The text check reads the core tree. It cannot establish native clipping,
focus, spoken feedback or presentation.

## Headless filter cost

The [paired test](../crates/moonframe-core/tests/command_palette.rs#L338)
uses the current demo in both workspaces. The original component is the
pinned file from `ed2b3f44` (Git blob `16b1c2a9`), the new one
`21039eb2`. Both use the same dev test executable. Each cycle fills
`toggle` and clears it. Order reverses each cycle. Discard 20 cycles
then retain 200. Time only `Workspace::send` through synchronous settling.
Check the resulting text outside the timer. [Raw nanoseconds](../scripts/explorer/raw/live/seven-6-filter.csv)
include every retained sample. Times below are milliseconds with
nearest-rank tails.

| Query | Version | Median | p95 | p99 |
| --- | --- | ---: | ---: | ---: |
| toggle | Before | 0.943 | 1.164 | 1.240 |
| toggle | After | 0.997 | 1.283 | 1.373 |
| Clear | Before | 1.671 | 2.050 | 2.122 |
| Clear | After | 1.711 | 2.155 | 2.283 |

The medians rose by about 54 and 40 microseconds. Concurrent builds
shared the machine. This compares the complete component changes on
nine commands and cannot attribute the difference to a single guard
or predict release frame times. No allocation or display samples here.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe-core --test command_palette
baseline=$(mktemp)
git show ed2b3f44:app/components/command-palette.luau > "$baseline"
PALETTE_BASE="$baseline" cargo test --locked -p moonframe-core --test command_palette filter_cost -- --ignored --nocapture
```
