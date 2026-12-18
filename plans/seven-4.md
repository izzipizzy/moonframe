# Replaying a picked command palette after exit

15 December 2026 · [Raw receipts and verdicts](../scripts/explorer/raw/live/seven-4-replay.json)

**16 of 16 draws reproduced in a second process.** The driver waited for
origin PID 84791 to exit before starting PID 84835 in another empty working
directory. Each origin project was already deleted. The second process
received only 16 fixed-format receipts on stdin. It built no workspace,
loaded no parent, ran no init and played back no input history.

| Origin inputs | Disabled Return | Enabled Return |
| --- | --- | --- |
| 360 and 640 requested width × light and dark × en-US and fr | 8 draws, zero sends | 8 draws, exactly one expected parent send each |

The [headless origin](../crates/moonframe-docs/examples/portable_replay.rs#L167)
mounted the real stateful command palette with three synthetic commands.
The parent resolved Fluent messages and the dark flag into props. The
component processed a query and, for the enabled case, a move to the
second match. The host armed a one-use picker and supplied the known
child owner. This exercises the pick handoff without native hit testing
or client discovery.

Each replay checked the requested overlay width, query, focus request,
translated placeholder and disabled reason, appearance label, absence
of the filtered item and exact submit payload. It sent the checked input's
Return message to the isolated update and compared every returned
destination and message before dropping them. These are simulated sends.
No parent received them. The test measures neither native focus, styling,
layout, pixels, accessibility nor latency. It uses separate live draws
for each combination. It does not re-theme a single capture.

## Trust and limits

- [CaptureGrant::portable_component](../crates/moonframe-core/src/workspace/capture/portable.rs#L38)
  requires a trusted host on each side to supply the exact owner, approved
  state and props, component files and digest. The example embeds the
  palette, kbd and key-hints at build time and stages them in a private
  temporary directory. The replay side removes even that copy before
  drawing. There is no client path, code, message or arbitrary data loader.
- [Issuance](../crates/moonframe-core/src/workspace/capture/portable.rs#L156)
  checks the grant, lifetime, current revision, full loaded component set
  and bytes, inputs, empty read set and full checked node against a fresh
  isolated VM. The host approves the inputs independently. A private or
  unexpected extra field fails equality even if invisible.
- Each 152-byte ASCII receipt carries `mfpr1`, the opaque draw revision,
  a SHA-256 pin over length-framed version, owner, component name, prelude,
  state, props and sorted source names and contents, and a SHA-256 check
  over the prefix and checked node. [Replay](../crates/moonframe-core/src/workspace/capture/portable.rs#L200)
  checks the pin before Luau execution and the tree before exposing it to
  the trusted host. The receipt cannot authorize dispatch. Digests are
  unsigned and guessable for low-entropy inputs. Use a trusted channel
  and only approved non-sensitive fixtures. The host must use the same
  build. Rust Debug representations are build-local, and the receipt
  does not attest the executable. The driver records its SHA-256 separately.
- Only closed component draws consisting of stacks, overlays and simple
  controls are supported. No strict mode, app reads, external owners,
  list windows, native resources or providers. Replay uses default words
  and styles. Locale and appearance travel only through approved props.
  Hidden upvalues, alias identity, clock and randomness are not restored.
  Equal draws cannot establish equivalence of future updates.
- Limits include 16 regular files totalling 512 KiB, 64 KiB combined
  plain input budget with depth 12, and the existing checked view and VM
  limits. Inputs allow string-keyed maps, nonempty lists, booleans, exact
  signed 32-bit integers, strings without U+FFFD and top-level nil. Keep
  source staging private and immutable while loading. Use this synchronous
  path only in a headless host or away from the window thread.

## Reproduce

The example uses the local Unix utility `/usr/bin/openssl dgst -sha256 -binary`
with stdin and a cleared environment. Only the host supplies a digest
function. Core adds no process calls or dependencies. The
[Python standard-library driver](../scripts/explorer/portable_replay.py)
runs from the repository root after the build.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --offline --locked -p moonframe-core --lib workspace::capture::portable
cargo test --offline --locked -p moonframe-docs --example portable_replay
cargo build --offline --locked -p moonframe-docs --example portable_replay
python3 scripts/explorer/portable_replay.py target/debug/examples/portable_replay
```

Three core and three example tests passed, including stale draws, wrong
owners, changed state or unused props, changed or missing helper code,
implicit app reads, invalid data, limits and incorrect expected sends.
All eleven driver rejections produced only the expected error code and
no stdout. They covered missing opt-in, client path or code, oversized
input, changed version, revision, pin or tree digest, swapped selection
and missing or extra receipts. Fresh revisions and process IDs vary by run.
