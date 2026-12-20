# Host-authorized edits on a picked instance

On 16 December 2026, both renderers changed the label of an enabled Luau job
action, submitted one job, restored the original component bytes through
a fresh review, then submitted a second job. The count survived both reloads.
The same review also changed text weight in a separate provider test.

## What the host authorizes

The [grant](../crates/moonframe-providers/src/window_agent/proposal/site/grant.rs#L54)
binds a trusted component name and full baseline, semantic action and ID,
one public site key, one field and a finite map of public choices to private
values. The host selects a unique trimmed line containing one plain
double-quoted literal. The grant computes and retains its byte range and
line. It rejects missing and repeated lines, escaped literals, multiline
statements, invalid values and oversized sources. The host must review
the complete baseline and the meaning of the choices. This selector does
not parse arbitrary Luau or prove behavior for future inputs.

* One offer on a connection with action discovery, inspection and an
  independently granted owner. The host chooses 1–16 choices. Keys use
  1–48 ASCII letters, digits, hyphens or underscores.
* Labels allow up to 96 ASCII bytes of letters, digits, spaces and limited
  punctuation. Weights use the runtime's weight names. Neither the label
  nor the weight value comes from the request.
* [Discovery](../crates/moonframe-providers/src/window_agent/actions/prefix.rs#L112)
  lists the public site, field and choice keys. These keys must be safe to
  disclose. The offer supplies no file name, paths, offsets, replacement
  text, source bytes, private state or authority to write.
* The [client](../crates/moonframe/src/e2e/palette_client.rs#L5) uses
  `picked` and the advertised request shape. The example below uses
  a placeholder revision. The site is implicit in the one offer.

```json
{"method":"propose_site","owner":"shell/job-card#build","action":"jobs.submit","id":"build","revision":"<picked revision>","change":"schedule"}
```

The host resolves `schedule` to `Schedule job`. An unlisted key, extra
field, other target, old draw, wrong baseline or absent permission fails
before queueing. The [worker](../crates/moonframe-providers/src/window_agent/proposal/site.rs#L349)
replays both programs for every loaded consumer. It checks full trees
after normalizing only the exact old and new value at the authorized
source line within the target action. The picked draw must change exactly
once. Each peer can change at most once under that same action. A private
nested click, off-target text, duplicate rendered occurrence, different
message or unrelated layout change cannot pass the comparison.

This edits shared component source. The pick scopes the request, but the
file can also affect other and future instances. One ungranted consumer
blocks the entire review. The first Rune attempt demonstrated this with
an inactive demo generated from the fixture's example. The journey now
uses a component without the extra demo. A [regression test](../crates/moonframe-providers/src/window_agent/tests/site.rs#L355)
keeps the hidden consumer and requires denial.

[Approval](../crates/moonframe-providers/src/window_agent/proposal/site.rs#L394)
checks the job identity, path, source, consumer set and revisions before
host publication. A click during replay invalidates approval. After a
successful commit the host keeps the undo record. A new connection,
fresh pick and `propose_site_undo` without a choice must match the applied
source, path, owner and action. Undo repeats the whole review against
current state. The original prefix API retains its disabled-reason policy
and uses the same worker, approval and [outcome](review-outcomes.md) path.

## Observations

The [job card](../crates/moonframe/src/e2e/palette_site.rs) is a disposable
stateful Luau fixture. The [GPUI test](../crates/moonframe/src/e2e/command_palette/journey.rs#L271)
and [Rune test](../crates/moonframe-rune/src/tests/command_palette/journey.rs#L457)
pick the actual text, inspect the new draw after a watcher reload, and
exercise the row using normal pointer input. The host checks `Queue task`
→ `Schedule job` → `Queue task`, `Pending 0` → `Pending 1` and final count 2.
Each connected client reads queued twice, written, loaded and then loaded
with observed draw. It cross-checks the fresh public revision and enabled
action by query. The host alone can verify the private label. The headless
client stops at loaded with draw unobserved. Presentation is unsupported
throughout.

Debug microseconds for one apply and one undo per renderer, starting from
`e4a2ea22` plus the in-progress changes. The final column includes worker
scheduling, validation, publication, watcher delay, client reads and
renderer checks. GPUI checks a settled inspector draw newer than the
pre-reload frame. Rune checks the first composed commit after the watch
event. The different observation points and debug builds preclude a
renderer speed comparison. The deterministic test driver services a
pending read and waits outside the live workspace borrow. These timings
do not establish interactive latency, display presentation or a production
frame budget.

| Run | Host | Review | Snapshot | Worker replay and comparison | Approval | Review to draw check |
|---|---|---|---:|---:|---:|---:|
| Initial | GPUI | Apply | 122 | 1581 | 21 | 224702 |
| Initial | GPUI | Undo | 75 | 1581 | 24 | 239182 |
| Initial | Rune | Apply | 261 | 3228 | 92 | 22437 |
| Initial | Rune | Undo | 157 | 2851 | 60 | 19049 |
| Field on undo | GPUI | Apply | 557 | 4815 | 121 | 233924 |
| Field on undo | GPUI | Undo | 382 | 4075 | 117 | 388783 |
| Field on undo | Rune | Apply | 368 | 3341 | 62 | 23787 |
| Field on undo | Rune | Undo | 368 | 4756 | 123 | 22500 |

The initial [GPUI](../scripts/explorer/raw/live/site-gpui.txt),
[Rune](../scripts/explorer/raw/live/site-rune.txt) and
[provider](../scripts/explorer/raw/live/site-providers.txt) transcripts
retain the site test blocks verbatim, excluding compilation and other tests.
The [repeat](../scripts/explorer/raw/live/site-undo-field.txt) concatenates
the same blocks in that order after undo discovery gained the field name.
Only apply advertises choices. Both runs had concurrent work on this machine.
No latency trend follows from two samples.

## Reproduction

30 provider unit tests, 3 integration tests, 2 GPUI journeys and 3 Rune
journeys passed in each recorded run. The [site cases](../crates/moonframe-providers/src/window_agent/tests/site.rs#L98)
include malformed grants, unsafe values, closed request shapes, stale
revisions, unauthorized sessions, ambiguous edits, private targets, ungranted
consumers and weight undo. Provider Clippy, formatting, file size and
sorting passed. Full workspace Clippy and archive indexing are integration
checks.

```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
rail() {
  /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- timeout 265 "${@:2}"
}
rail site-provider-field cargo test --locked --offline -p moonframe-providers --lib --test palette_review -- window_agent::tests::prefix window_agent::proposal::prefix window_agent::transport connected_client_verifies only_the_host_can_publish window_agent::tests::site authorized_site --nocapture --test-threads=1
rail site-gpui-field cargo test --locked --offline -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging,studio -- e2e::command_palette::journey:: --nocapture --test-threads=1
rail site-rune-field cargo test --locked --offline -p moonframe-rune --lib -- command_palette::journey:: --nocapture --test-threads=1
rail site-provider-clippy-field cargo clippy --locked --offline --no-deps -p moonframe-providers --lib --tests
rail site-workspace-format cargo +nightly-2026-06-20 fmt --all -- --check
rail site-size just check-file-size
rail site-sorted just check-sorted
```

For the recorded runs, capture both output streams and retain the test blocks
starting with `test window_agent::tests::site::`, `test authorized_site_`
or the renderer's `::journey::authorized_site ...` through their terminating
`ok`. Parse JSON after `journey-wire ` including when it follows a test name.
For each run, 22 GPUI, 22 Rune and 18 provider wire pairs passed checks for
the expected sequence, matching proposal and revision, fresh query revision,
unsupported presentation and absence of private fixture strings.

## Watcher regression on the earlier Files journey

The [Linux Rune run](https://github.com/moonframehq/moonframe/actions/runs/49884987052/job/153730814673)
at `e4a2ea22` changed the shell draw during single-module undo. The log
does not include individual notify events. A reproducible cause is the
gap between moving the old file aside and publishing the replacement.
Reading that path while vacant forced a full reload. GPUI already
prepares the final path after collecting changes. The [Rune watcher](../crates/moonframe-rune/src/watch.rs)
now allows a missing main.luau entry 20 ms to settle on the notify
thread before reading. An existing entry incurs no delay. This keeps
the UI thread and queue lock free. A longer gap, a real deletion or
a mixed burst still results in a full reload.

The regression moves the file aside, publishes a replacement during
the settling step, verifies that only the module was prepared, then
removes it and checks for full reload. The real Files apply and undo
test also passed on macOS. Linux confirmation requires a new CI run.
