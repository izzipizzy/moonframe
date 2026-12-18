# Reviewing a disabled reason prefix

The [host proposal](../crates/moonframe-providers/src/window_agent/proposal/prefix.rs#L118)
takes the trusted component name and complete baseline from its host.
The [client](journey-5.md) can propose a literal through an explicit grant.
The request carries no source, path, replacement range or approval.
The host checks the versioned action pick against the loaded instance
and requires a disabled declaration with one proven
`disabled_reason_prefix` text site. A direct capture cannot substitute
for a pick.

The [rewrite](../crates/moonframe-providers/src/window_agent/proposal/prefix.rs#L29)
inserts 1–48 ASCII letters, digits, spaces, hyphens or colons, including
at least one letter, between the quotes of
`local DISABLED_REASON_PREFIX = ""`. This must be the first statement
after blank lines and simple comments starting with two hyphens and a
space. The only other occurrence of the name must have the expected
concatenation spelling. This deliberately narrow convention can reject
valid Luau. It depends on independent host trust in the full program.

1. [Capture](../crates/moonframe-providers/src/window_agent/proposal/prefix.rs#L166)
   requires the original draw and grants for every loaded consumer.
   [Preview](../crates/moonframe-providers/src/window_agent/proposal/prefix.rs#L234)
   reuses the isolated component review with each owner's inputs.
   Only exact prefix additions or removals on nonempty text at the
   recorded line can differ. The picked row must change exactly once.
   Public rows require the tag. Private reasons rendered from that same
   site also change and remain private. Whole-tree comparison protects
   other labels, control messages, focus requests and actions.
2. [Approval](../crates/moonframe-providers/src/window_agent/proposal/prefix.rs#L273)
   checks the original peers and fresh host-supplied bytes again.
   A changed peer invalidates approval even when the picked draw stayed
   current. The host submits the patch to the existing publication worker
   separately and retains the undo record only after success.
3. [Undo](../crates/moonframe-providers/src/window_agent/proposal/prefix.rs#L200)
   requires a fresh qualifying pick with the same owner, target, component
   and source path, plus exact applied bytes. It restores only the approved
   baseline. The current peers and new input go through a new preview
   and approval. The record cannot prove who last wrote identical bytes.

All operations are on demand. The builder performs no filesystem I/O.
Review is synchronous, skips initialization and checks current draws.
The host still reviews the whole file and its effect on future consumers.
There are no timing or native display claims here.

## Reproduce

Four [builder tests](../crates/moonframe-providers/src/window_agent/proposal/prefix/tests.rs)
and five protocol tests passed, including the production palette flow.
The builder tests use a separate two-instance Luau component to exercise
stale peers, foreign undo, disk drift, absent or duplicate tags, changes
to unrelated text even on the same line, and malformed or ambiguous input.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked --offline -p moonframe-providers --lib prefix::
```
