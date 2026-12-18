# Operating one live owner

The host supplies an `ActionScope` with a loader namespace and either
`ActionPermission::Read` or `Operate`. Both may discover. Only the latter may
invoke. A miniapp named `acme` reaches `acme:` owners, including copies.
No request field selects a permission or namespace.

For the framed Files tab in the live edit fixture, select the root file
using the mounted instance name.

```rust
let owner = "explorer#files";
let catalog = ws.view_actions(owner, scope)?;
let target = SemanticAction {
    action: "explorer.select".into(),
    id: "/sample/main.rs".into(),
};
ws.invoke_action(owner, scope, &target, &catalog.revision)?;
```

Discovery uses the real bounded view tree, stopping at other owners. Each
entry gives the public action and ID, selection, disabled status, ambiguity
and support for dispatch. The only supported effect here is sending the
control's own local click message. The mod can request further effects in
its update. Clipboard, command, window and explicitly routed clicks are
unsupported. No client supplies a destination, message, field value or code.

The opaque revision covers the slot lifetime, owner, loads and draws,
including virtual row refreshes. Rediscover after a redraw, even if the same
ID reappears. The revision is a freshness check. Authorization is checked on
every call. A workspace with no new input cannot detect a filesystem
replacement on its own. Discovery covers built rows only.

## Try the two workloads

Run from the checkout. Each process keeps a single real Workspace with the
bundled Explorer, editor and Layout picker, a static directory listing and
no external effect runner. In a terminal, the first line describes the
requests. With piped input, send one JSON object per line and read one reply
per line.

```sh
cargo run -p moonframe-docs --example actions
```

```json
{"method":"describe"}
{"method":"actions","owner":"explorer"}
{"method":"invoke","owner":"explorer","action":"explorer.expand","id":"/sample/src","revision":"unused"}
```

The last reply has error code `unauthorized`. Start an operating
session with the flag below. Copy each revision from the preceding catalog.
This fixture uses the sidebar. Rust files offer selection and Markdown
files offer opening. Expand `src` to discover the nested Rust file.

```sh
cargo run -p moonframe-docs --example actions -- --operate
```

```json
{"method":"actions","owner":"explorer"}
{"method":"invoke","owner":"explorer","action":"explorer.expand","id":"/sample/src","revision":"FIRST"}
{"method":"actions","owner":"explorer"}
{"method":"invoke","owner":"explorer","action":"explorer.select","id":"/sample/src/main.rs","revision":"SECOND"}
{"method":"actions","owner":"explorer"}
{"method":"invoke","owner":"explorer","action":"explorer.open","id":"/sample/readme.md","revision":"THIRD"}
{"method":"actions","owner":"looks"}
{"method":"invoke","owner":"looks","action":"looks.layout","id":"joined","revision":"PICKER"}
{"method":"actions","owner":"looks"}
```

Success returns `{"dispatched":true}`. Replay the expansion with its old
revision for `stale`. Try `explorer.open` on main.rs with a current revision
for `missing`. Other codes are `disabled`, `ambiguous`, `truncated`,
`unsupported`, `unauthorized` and `invalid_request`. Tests check selection,
the editor tab request and the actual layout topic inside the workspace.
Dispatch alone guarantees none of those outcomes.

## Query and follow one control

Both read and operate grants allow an exact query and a subscription. Only
operate allows clicks. The host chooses whether to offer subscriptions and
must pass the current scope on every observation. This example grants access
to Explorer and Looks only. None of these methods accepts a namespace,
permission, arbitrary field name or message.

In one `--operate` session, copy the revision from the query into both
following commands. The subscription itself leaves the revision unchanged.

```json
{"method":"query","owner":"looks","action":"looks.layout","id":"joined"}
{"method":"subscribe","owner":"looks","action":"looks.layout","id":"joined","revision":"PICKER"}
{"method":"invoke","owner":"looks","action":"looks.layout","id":"joined","revision":"PICKER"}
{"method":"unsubscribe","owner":"looks"}
```

A query returns `owner`, `permission`, `revision` and one `item` with the
same public fields as an actions entry. Disabled and unsupported items are
readable. Ambiguous or absent targets fail. Subscribe returns the same
snapshot with `subscribed: true`. Each owner has room for one target.
A second subscription returns `already_subscribed` and leaves the first
intact. Unsubscribe by owner returns `unsubscribed: true` or
`not_subscribed`. Closing the session drops every subscription.

If the click changes the selection, its reply looks like this.

```json
{"dispatched":true,"changes":[{"owner":"looks","permission":"operate","revision":"NEW","item":{"action":"looks.layout","id":"joined","selected":true,"disabled":false,"supported":true,"ambiguous":false}}]}
```

The host checks all subscribed owners after dispatch because a topic can
change another owner. There is still one reply per input line. No changes
means no `changes` field. A redraw that changes only the revision stays
silent, so query again before relying on an old revision. A subscription
to `explorer.expand` on `/sample/src` ends when the click replaces that
action with `explorer.collapse`. Its final change contains the owner,
`subscribed: false` and an error with code `missing`. Rediscover to follow
the replacement. Every error includes a recovery hint. The line limit is
32 KiB including the newline. The reader discards the rest of an oversized
line and resumes at the next command.

### Embedding

```rust
let current = ws.query_action(owner, scope, &target)?;
let (initial, mut watch) =
    ws.subscribe_action(owner, scope, &target, &current.revision)?;
// Deliver initial.data() once. After each host update, with the current grant:
if let Some(change) = watch.observe(&ws, scope)? {
    deliver(change.data());
}
```

Keep one cursor per permitted target and bound the number per client. A
cursor holds a single snapshot and a private slot lifetime stamp. It never
starts a task, queues history, runs a view or requests a frame. Observing
an unchanged revision skips the tree walk. A changed revision rebuilds the
bounded owner catalog and compares only the requested item. Permission
changes also produce a snapshot if access remains valid. Intermediate
updates between observations can coalesce.

Drop the cursor on any observation error. Lost access, an incomplete tree,
a missing owner or target, ambiguity and a failed view all end it. A new
slot with the same owner name yields `stale` even when the host never
observed the gap. This tracks slot lifetime and built controls, so a retained
slot hidden by the host still needs the host's own visibility policy.
The JSON adapter runs locally over stdin and stdout. No listener or new
provider capability is installed.

## GPUI

Providers already granted `moonframe.view` can call `actions` or `invoke`
with the same arguments minus `method`. This existing grant also allows
`act`, so it carries operating permission. A host needing discovery alone
should use the core read scope. The provider adapter checks the loader grant
and namespace, binds the revision to the front window and validates and
dispatches in one window job through `act_on_view`. Window transport failures
remain capability errors. The existing `tree` and `act` methods retain their
broader responses.

Only the semantic projection crosses these new interfaces. Labels, input
contents, raw state, messages, source and diagnostics stay out. Authors must
treat semantic IDs as public to authorized readers. Explorer IDs include
project paths, so keep real catalogs private.

## Developer inspection in the same session

Pass `--inspect` at process startup to enable bounded trace history for the
two fixture owners. Combine with `--operate` only if the client should also
dispatch. `describe` reports both grants. Use the latest revision from
`query` and the same action and ID for the following request.

```json
{"method":"explain","owner":"explorer","action":"explorer.expand","id":"/sample/src","revision":"CURRENT"}
```

This returns the [redacted row report](live-explain.md). A request cannot
enable inspection, ask for private fields, or cross the owner allowlist.
After an update, query again. An old control can disappear completely
(`missing`) or remain with a newer revision (`stale`).

## Developer capture

Add `--capture` at startup to save one authorized owner in memory.
Use `revision`, `capture`, `replay` and `release` with the same session.
See [live capture](live-capture.md) for the request sequence, one-shot
app checks, permission boundaries and native tests.
