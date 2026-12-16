# Review a hint change on the picked component

A private client can propose emphasis for an existing hint beside a
disabled action. The [host](../crates/moonframe-providers/src/window_agent/proposal.rs)
chooses the owner, trusted module, literal hint and public semantic target.
The client chooses the weight after inspecting the disabled control.
The host reviews the resulting source and decides whether to keep a patch.
The proposal path leaves both the running view and the file untouched.

## Host policy

Configure the agent before installation. In the
[DevTools Source example](../crates/moonframe-docs/examples/review_hint.rs),
`source` contains the trusted DevTools module. The user is editing a
different, disposable shell. Neither source travels over the client pipes.

```rust
let (agent, client) = WindowAgent::new(CaptureGrant {
    owner: DEVTOOLS,
    inputs: &[],
});
let (agent, reviews) = agent
    .with_actions(ActionPermission::Read)
    .with_inspection()
    .with_hint_proposals(
        source,
        "saves, and the window reloads",
        SemanticAction { action: "devtools.save".into(), id: "source".into() },
    );
```

The three grants can be set in any order. Discovery and inspection alone
cannot request review. A proposal grant cannot invoke an action or install
an edit. The existing [live edits](window-edits.md) still require separate
authorization for their exact sources. Use public owner and target
identifiers only. The host decides which hint belongs to the action.

## Client exchange

1. Check `describe.requests` for `propose` and wait for a successful pick.
   [Discover](window-actions.md) with `{"method":"actions"}`, then query
   each relevant disabled, supported, unambiguous target.
2. Explain the query revision. In the shipped Source view the disabled
   control declares `clean` and possible effects `write` and `reload`.
   An eligible explanation adds
   `"proposal":{"changes":["hint_semibold","hint_bold"]}`. Stop if the
   evidence does not distinguish a unique eligible target.
3. Choose an offered token. Copy the owner, action, ID and revision from
   the query. The following illustrates the resulting request and reply.

```json
{"method":"propose","owner":"devtools","action":"devtools.save","id":"source","revision":"R","change":"hint_semibold"}
{"proposed":true,"changed_styles":1}
```

This confirms delivery for review. The client receives no file location,
code, hint text, editor contents, approval token or write authority. It
cannot choose a replacement label, source range, property or destination.
Keep the connection open during review. A new proposal needs a new pick
and session.

## What the host checks

The adapter checks the pick, grants, target, disabled state, declaration
and original revision again. It accepts a unique, unescaped double-quoted
literal in a single-line `ui.text { "…", ... },` entry with no existing
weight. It inserts a fixed Luau weight field from the allowed choices.
The [worker](window-worker.md) replays the baseline for stream requests.
The window stages the candidate against the exact captured source, checks
the full tree and requires one weight change on the named hint with no
text or layout changes. Direct submissions run synchronously.

Keep the bounded review receiver with the host. Use `try_recv` on a window
turn or wait on a separate thread. Show the reviewer the owner, target
and exact difference between `HintReview::before()` and `after()`.
Dropping the review or calling `reject()` discards it. Approval consumes
that specific review. The client has no method to approve or replace it.

On explicit approval, obtain the current trusted source off the UI thread
and call `review.approve(&current)`. This returns a result receiver.
Different bytes anywhere in the module give `conflict`. Otherwise the
usual window wake runs `drain_live` to recheck the session and original
draw. A changed draw invalidates approval. Release, disconnect or window
close revokes pending approval. Never wait on the window for a result.

Only a successful decision yields an `ApprovedPatch`. The host can keep it
after the session closes. `patch.apply_to(&latest)` compares every byte
again and returns the candidate contents or `conflict`. The provider has
no file I/O or automatic merge here. Hosts exporting a diff or performing
a later write own destination checks and concurrency control at commit.
The example exports a separate patch only on explicit approval.

## Coverage

The [tests](../crates/moonframe-providers/src/window_agent/tests/save/proposals.rs)
drive the shipped editor, two real pipes, replay worker and a separate
reviewer. They also exercise denial, malformed requests, stale input,
changed source before and after approval, replacement attempts, release
and connection teardown.

```sh
cargo test --locked -p moonframe-providers --lib -- window_agent::tests::save::proposals::
```
