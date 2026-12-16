# Actions in a picked window

The [inbox launcher](../crates/moonframe-app/examples/window_agent.rs) accepts
`MOONFRAME_INBOX_ACTIONS=operate,inspect just window-agent rune` or the same
command with `gpui`. Use a private stdin/stdout pair. Click **Pick conversation**
and pick a row. Wait for `{"method":"status"}` to report `ready`.

| Launcher setting | Public actions | Invoke | Redacted explanation |
| --- | --- | --- | --- |
| Unset, including with an edit grant | No | No | No |
| `read` | Yes | No | No |
| `operate` | Yes | Yes | No |
| `inspect` or `read,inspect` | Yes | No | Yes |
| `operate,inspect` | Yes | Yes | Yes |

The host sets `WindowAgent::with_actions(ActionPermission::Read)` or
`Operate` before installation to share the picked owner key and its action
catalog. `with_inspection()` adds redacted explanations. Either builder
order works. By itself, inspection retains reads for a known owner.
The inbox launcher's `inspect` shorthand explicitly grants both read and
inspection. Capture and edit grants confer neither.

An additional [proposal grant](reviewed-edits.md) lets a client suggest
emphasis for one host-designated hint. Both discovery and inspection are
required. Only the host can review and keep the patch. See the
[two-process example](review-session.md) for an end-to-end run.

## Discover the owner

A fresh client sends `{"method":"describe"}` and looks for the exact
`{"method":"actions"}` entry in `requests`. This shape requires an explicit
`with_actions` grant. `permission` describes capture and edit access.
`action_permission` and `inspection_enabled` describe action access.
Neither `describe` nor `status` names the owner.

After a successful pick, send `{"method":"actions"}`. The response contains
`owner`, `permission`, the current draw's `revision` and `actions`. Copy the
owner and a supported, unambiguous item's `action` and `id` into a query.
Use the query revision to explain it. The [Save session](save-session.md)
finds a disabled control this way. An explicit owner still works, as in
`{"method":"actions","owner":"inbox"}`. Only the catalog request can omit it.

The adapter returns `unauthorized` without discovery access and `no_capture`
for a granted session awaiting a pick, after rejection or after release.
It checks the original instance and current inputs again on each discovery.
A replacement instance returns `stale`. Neither a wrong owner nor extra
request fields can redirect the grant.

## One exchange

Send one object per line. Substitute the latest query or catalog revision
for `R`. The owner is an assertion against the pick. A client cannot
redirect a request to another window, instance or child mount.

```json
{"method":"actions"}
{"method":"query","owner":"inbox","action":"inbox.open","id":"1"}
{"method":"explain","owner":"inbox","action":"inbox.open","id":"1","revision":"R"}
{"method":"subscribe","owner":"inbox","action":"inbox.open","id":"1","revision":"R"}
{"method":"invoke","owner":"inbox","action":"inbox.open","id":"1","revision":"R"}
{"method":"changes","owner":"inbox"}
{"method":"unsubscribe","owner":"inbox"}
```

- Discovery returns the Workspace catalog. Query returns `owner`,
  `permission`, `revision` and one `item`. Grant access only when the owner
  key, action names and IDs are shareable. These are public identifiers
  supplied by the app. Keep private paths and editor contents out of them.
- Explain checks the unique target and revision before calling
  `explain_row(..., false)`. It leaves existing host tracing alone. The
  last event can be absent. Clients cannot request private inspection,
  arbitrary reads, source, state, messages or a destination.
- Invoke performs the current supported, enabled local click through
  `Workspace::invoke_action`. A successful `{"dispatched":true}` requests
  a host refresh. The mod's normal effects can run in a live host.
  Dispatch does not guarantee completion. Grant operate accordingly.
- Subscribe returns the initial query with `subscribed:true`. One cursor
  fits per session. A successful invoke includes `changes` only when the
  watched item changed or the watch ended. To observe other input, send
  `changes` explicitly. It returns an empty array or one snapshot or
  terminal entry under `changes`. A remount, for example, yields
  `{"changes":[{"owner":"inbox","subscribed":false,"error":{"code":"stale"}}]}`.
  Unsubscribe returns `{"unsubscribed":true}` for an active cursor.
- Observations coalesce intermediate draws. There is no push stream,
  timer, host polling or queued history. An unchanged item can still have
  a newer revision. Query again before acting. Release uses the original
  capture revision and drops the cursor. Closing the connection also
  ends the session.

The [adapter](../crates/moonframe-providers/src/window_agent/actions.rs)
rechecks the captured instance and allowed inputs against the live draw.
A same-name remount requires a new session even with a fresh revision.
The [transport](window-transport.md) keeps its 4 KiB limit for ordinary
requests. The four to six field target shapes allow 32 KiB including
the newline, enough for a fully escaped 4,096-byte ID. Duplicate keys
and extra fields are rejected.

## Verification

The [provider tests](../crates/moonframe-providers/src/window_agent/tests/actions.rs)
use the real Luau loader, picker, inbox and private channel. They cover
grant separation, rejected picks, changed input permissions, wrong windows,
stale revisions, watch changes, remounts, release, queued discovery during
close and recovery after a live click. Run
`cargo test --locked -p moonframe-providers --lib -- window_agent::tests::actions window_agent::transport`.
