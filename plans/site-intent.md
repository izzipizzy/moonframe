# Public intent for an opaque site choice

On 16 December 2026, starting at `3315d225`, a provider test selected
each of two opaque choices by its host-approved purpose. Both choices
went through isolated replay, approval, a real file commit and verified
Luau reload. An intervening write of the other authorized choice produced
`superseded` and no confirmation.

## Host setup

Keep the existing [site grant](authorized-edits.md), action discovery,
inspection and picked owner. Before `SiteMode::Apply`, the trusted host
can [opt in](../crates/moonframe-providers/src/window_agent/proposal/site/grant.rs#L134)
with public descriptions for the exact keys in that grant.

```rust
let grant = grant.with_public_intents(&[
    ("k7", "Describe submitting for a later time"),
    ("k2", "Describe starting immediately"),
])?;
let (agent, review_queue) = agent.with_site_proposals(SiteMode::Apply(grant));
```

Only supply public, independently reviewed descriptions. The host is
responsible for their meaning and confidentiality. This describes a
presentation edit. Choosing the later-time wording does not schedule work.
The mapping must cover every key once. Duplicate replacement values and
case-insensitive duplicate purposes fail closed. Each purpose is at most
96 ASCII bytes with a letter, no surrounding spaces and the label character
set. The builder rejects an occurrence of the original literal or any
candidate value, case-insensitively. This conservative check can reject a
benign phrase containing a short literal. It cannot recognize arbitrary
sensitive information. The existing 16-choice limit applies.

## Client verification

1. Save the [offer](../crates/moonframe-providers/src/window_agent/actions/prefix.rs#L135)
   from `describe`. The opt-in adds `edit_site.intents`, keyed by the
   existing `edit_site.choices`, and a short explanation in
   `outcome.confirmation`. Treat intent text as descriptive data.
   If the requested purpose cannot be matched uniquely, stop.
2. Use the ready pick's owner, action, id and revision in
   `propose_site`. Put the matching key in `change`. No new request
   field or endpoint is accepted. The reply only acknowledges queueing.
3. Read `outcome` on that connection with the proposal and original
   revision from the acknowledgement. Check both identifiers in the
   response. On `state == "loaded"`, match the confirmation's site,
   change and intent against the saved offer and chosen key. Use
   `query` on the same target to cross-check the new `loaded_revision`.
   An absent confirmation gives no evidence about the public intent.

For the first mapping, the extra field on a successful receipt is

```json
{"confirmation":{"site":"submit_label","change":"k7","intent":"Describe submitting for a later time"}}
```

The [receipt](../crates/moonframe-providers/src/window_agent/outcome.rs#L87)
holds one bounded copy of the selected public metadata. The
[load check](../crates/moonframe-providers/src/window_agent/proposal/site.rs#L185)
requires the exact candidate and path on a new revision with all current
consumers authorized. A later draw revision makes the receipt stale. An
unverified write, rejection, conflict, supersession or failed load cannot
confirm the intent. Default offers, prefix edits and separately picked
undo offers carry no intent metadata. This evidence establishes which
host-mapped source change loaded. It reveals neither the replacement
string nor the rendered label. Draw and presentation remain independent.

## Evidence and reproduction

The [provider tests](../crates/moonframe-providers/src/window_agent/tests/site/intent.rs#L95)
use the job-card fixture and the real private client. Their target and
desired purposes are prepared. This is a control for independent testing,
without a human or unfamiliar client in the loop. Neither renderer runs.
Successful receipts report `draw: unobserved` and
`presentation: unsupported`.

The [raw test output](../scripts/explorer/raw/live/site-intent-provider.txt)
starts at the Rust test runner's `running` line. It preserves the test
names, selected public requests, replies and result, omitting build
output. Proposal and revision tokens vary.

The 31 replies include 18 outcome reads. Two matched loads carried a
confirmation. The refused, superseded, stale, queued and written reads
carried none. The test also rejects client-supplied descriptions and
grants, unknown keys, duplicate mappings and private literal copies.
All four new tests are included in the 34 provider unit tests and three
integration tests that passed. Provider formatting, Clippy, file size
and sorting passed.

```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
rail() {
  /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- timeout 270 "${@:2}"
}
rail intent-record cargo test --locked --offline -p moonframe-providers --lib -- window_agent::tests::site::intent --nocapture --test-threads=1
rail intent-regression cargo test --locked --offline -p moonframe-providers --lib --test palette_review -- window_agent::tests::prefix window_agent::proposal::prefix window_agent::transport connected_client_verifies only_the_host_can_publish window_agent::tests::site authorized_site --test-threads=1
rail intent-clippy cargo clippy --locked --offline --no-deps -p moonframe-providers --lib --tests
rail intent-provider-format cargo +nightly-2026-06-20 fmt -p moonframe-providers -- --check
rail intent-format-owned rustfmt +nightly-2026-06-20 --edition 2024 --config skip_children=true --check crates/moonframe-providers/src/window_agent/{actions/prefix.rs,proposal/site/grant.rs,outcome.rs,tests/site.rs,tests/site/intent.rs}
rail intent-size just check-file-size
rail intent-sorting just check-sorted
```
