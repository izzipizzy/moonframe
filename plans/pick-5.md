# Discover the picked public command

A fresh private WindowAgent client can start with `{"method":"describe"}`.
Look for the exact `{"method":"picked"}` request. After a ready pick, send it
unchanged. The response has the existing `query` shape. Copy `owner`,
`revision`, `item.action` and `item.id` into `explain` if advertised. No scan
of the catalog, label match or selection guess is needed.

The host authorizes the exact owner and inputs. Only `with_actions(Read)`
or `with_actions(Operate)` enables discovery. Inspection alone retains reads
of a known owner. WindowAgent uses its existing app action scope and accepts
no owner, namespace or other arguments for `picked`. Inspection, operation,
edit and approval permissions remain separate.

| Situation | `picked` result |
| --- | --- |
| No action discovery | `unauthorized` |
| Waiting, rejected or released | `no_capture` |
| Current owner-only pick, even with public actions nearby | `missing` |
| Original draw replaced by filtering | `stale`, even when the same ID survives |
| Current public command | One public action snapshot, including disabled state |

Use a fresh pick session after a draw change. A catalog refresh can find
current controls but cannot refresh the original hit.

### Why action tracking is opt-in

Initially every armed hit carried an action revision. This broke the
[GPUI popout regression](../crates/moonframe/src/e2e/window_agent.rs#L537).
When two windows drew the same owner, the main window's hit could be
older than the current draw. A client that had asked only to capture
the component then received a stale-action error.

WindowAgent now opts into action tracking only when the host grants
discovery. Owner-only sessions still check the owner, input permissions
and current draw at capture. They ignore action metadata left by an old
frame. Action sessions reject outdated hits even if the same ID still
appears. A secondary window cannot consume the main window's grant.

## Reproduce

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked -p moonframe-providers --lib -- window_agent::tests::picked
```

The [protocol tests](../crates/moonframe-providers/src/window_agent/tests/picked.rs)
load the shipped palette demo and use the real private client and workspace.
The host supplies the hit through the core picker. Native hit testing,
presentation and review are separate experiments.

All five tests passed. The fresh client found the unselected `demo.choose`
command `reload`. The explanation matched the core report and returned
`unavailable` with the [guard definition](../app/components/command-palette.luau#L170).
The test locates the line in source each run. The private display text
“Save changes first” stayed out of replies. Even with operation granted,
invocation returned `disabled`. No request ran a view or requested a redraw.
The checks also cover stale and private hits, release, injected arguments
and the separation of action discovery from known-owner inspection.
