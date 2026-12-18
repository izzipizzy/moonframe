# Can an agent discover a command in a running component?

15 December 2026 · [Framework review](framework-progress.md) ·
[71 requests and replies](../scripts/explorer/raw/live/agent-audit-v1.jsonl)

This records the baseline before typed palette commands. The
[follow-up](framework-progress.md#command-palette-results) exposes two
commands on the child and preserves the empty parent catalog.

**A replayable component can expose no public actions at all.** The
command palette is the third workload in the [original plan](semantic-runtime.md#the-explorer-experiment).
It has its own query and highlight. It sends the chosen command to its
parent. That gives us a way to test whether an agent can follow a command
across two owners while the host keeps private commands to itself.

## Permission checks

I rebuilt the [headless example](../crates/moonframe-docs/examples/actions.rs)
and started five fresh processes. Each client sent `describe`, read the
advertised owners and chose actions by target ID from the returned catalogs.
The client knew the desired file or conversation. The host chose the
authorized project, inputs and owners. The file listing and conversations
were synthetic. This host drops outgoing provider requests.

| Case | Grants | Result |
| --- | --- | --- |
| default | Read | Could subscribe. Invocation, explanation and capture refused. |
| operate | Operate | Selected the README. Explanation and capture refused. |
| inspect | Read, inspect | Explained the README. Invocation and capture refused. |
| explorer | Operate, inspect, capture | Expanded src, rediscovered main.rs and selected it. The explanation named `selected_item` and [the row](../app/mods/explorer/main.luau#L277). |
| inbox | Operate, inspect, capture | Opened row 2. The explanation named `open_item` with no source line. |

The last two clients watched selection change, then tried the previous
revision. Both invocation and explanation returned `stale`. The original
draw still replayed with `matches=true, current=false`. After release,
both replays returned `no_capture`. Both explanations marked winning
style, allocated bounds and presentation unknown. A predicate name comes
from the author. It cannot identify every contributing expression.

## Command palette

In four more processes I granted operation, inspection and capture to one
owner at a time. I used the [demo](../app/components/demos/command-palette.luau)
unchanged and compared two copies of the [component](../app/components/command-palette.luau#L347).
The demo has nine entries. Its handler records the selected ID and closes
the overlay. It never executes the commands described by the labels.

| Public actions | Parent mod | Palette instance |
| --- | ---: | ---: |
| Stock | 0 | 0 |
| One opt-in row | 0 | 1 |

All four captures replayed and matched their current draws. In the second
copy I added only this field beside the row's existing `selected` field.

```luau
semantic = if command.id == "theme" then { action = "demo.choose", id = command.id } else nil,
```

The child advertised `demo.choose` for `theme`. Its explanation had no
source line or selection predicate. Invocation reported dispatch, the
catalog became empty, and a second invocation with the old revision
failed as stale. The earlier draw still replayed. This shows how a client
can use an explicitly public action. The replies alone cannot establish
how many messages the parent received, whether an external effect completed
or which pixels changed. The test gave the host the child key in advance.

**Design consequence.** Keep public commands opt-in. A generic palette can
display private document or session names. Derive public identity and
availability from the application's command declaration, check them at
dispatch and preserve the parent boundary. Let an authorized developer
resolve the declaration from a pick. The [next trial](framework-progress.md#next-milestone)
should prove this without a hard-coded row or prior knowledge of its owner.

## Reproduce

Apple M4 Max, macOS 27.0.1, arm64. This was a functional check with no
display or timing samples. I repeated all nine sessions with fresh
processes, mapping each recorded draw token to its new value. All 71
replies matched, including denials and stale requests. This repeats
the client operations from the beginning. The original captures still
belong to the processes that created them.

Run from the repository root.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo build --locked -p moonframe-docs --example actions
client=target/debug/examples/actions
work=$(mktemp -d)
mkdir -p "$work/mods/palette" "$work/components"
git show ed2b3f44:app/components/demos/command-palette.luau > "$work/mods/palette/main.luau"
git show ed2b3f44:app/components/command-palette.luau > "$work/components/command-palette.luau"
echo 'return mod { view = function() return ui.mount "palette" end }' > "$work/main.luau"
"$client" --inspect --operate --capture --app "$work" --owner 'palette/command-palette#demo'
```

Send the recorded `request` objects for that case and owner, one per line.
Use the current catalog revision in place of the recorded token. Retain
the earlier token for stale calls and historical replay. Repeat with
`--owner palette`. Add the field above only in the scratch component
and repeat both runs. The record orders the parent before the child.

For the first three cases use the binary alone, then with `--operate`
or `--inspect` respectively. For Explorer use all three flags without
`--app` or `--owner`. For Inbox add
`--app crates/moonframe-app/examples/window_agent --owner inbox`.

SHA-256 of the local inputs and executable follows.

```text
demo       c89df221d9c691492af8678d414374b13602bd7bb4b38ad7b2b5b519d5bff02a
component  7caa4cc8f72d976399cac7c82dd59c03606da33051fd9f27a956471397db390b
actions    9ae80ed277aa36aeb0c49f482c73c4b5dc987d814c27a88f03e30faf7edb6b99
```
