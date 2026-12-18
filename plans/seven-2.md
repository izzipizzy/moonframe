# Typed row actions

A public row can now share the declaration used by a button. The application
chooses what to expose and rechecks availability in its update handler for
queued input. The helper clones the row and leaves the original untouched.

```luau
local choose = ui.declare_action {
    action = "demo.choose",
    id = "theme",
    effects = { "send" },
    available = function(enabled: boolean): (boolean, "available" | "unavailable")
        return enabled, if enabled then "available" else "unavailable"
    end,
}
return choose.row(can_run, ui.row { ui.text "Theme" })
```

[Binding](../crates/moonframe-core/src/prelude.luau#L136) keeps the frozen
target and matcher. [Rust validation](../crates/moonframe-core/src/node/read/layout.rs#L141)
checks the final table, including changes made after binding. An enabled row
must send precisely its public pair locally. A disabled row has no click.
Put shortcuts on the containing control. Row-local keys, title-bar drag,
pointer presses, context clicks, copy and modifier-enriched messages would
create competing routes or a different payload and are rejected.

| Built row | Catalog disabled | Catalog supported | Invocation with current revision and operate permission |
| --- | --- | --- | --- |
| Enabled | false | true | Sends the target once |
| Disabled | true | false | Returns `disabled` |

The table assumes a unique target. A stale revision still fails before
activation. [Traversal](../crates/moonframe-core/src/view_access.rs#L731)
keeps the button role even when the click disappears. It stops clicks from
reaching enclosing controls. Enter and Space addressed to a disabled row
cannot run a dialog default. Escape can still dismiss the dialog.
The declaration in `stack.extras.declaration` stays out of the operating
catalog. The declared `send` effect does not prove parent receipt.

## Verification

Eight focused core tests passed with debug info and incremental builds off.
The [four row tests](../crates/moonframe-core/src/view_access/tests/rows.rs)
use real Luau workspaces. They check one delivery followed by disablement,
named and positional activation, option selection, overlay keys, malformed
bindings, frozen control reuse and ordinary rows with private messages.
The other four cover Save validation and dispatch, ordinary view actions
and overlay precedence.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked -p moonframe-core --lib -- view_access::tests::rows:: view_access::tests::save::declarations_reject view_access::tests::save::devtools_save_tracks tests::view_access::acting_sends tests::view_access::an_open_layer
```

This is a headless core result. Native accessibility requires separate host
verification. In particular, [GPUI](../crates/moonframe/src/render/named.rs#L24)
gates stack naming on clickability, which is false for disabled rows.
No timing or presentation measurements were taken here.
