# Worker review in Cairn

16 December 2026. Shared checkout at `3315d225` plus current work.

## What changed

The prior [mounted journey](mounted-review.md) closed after both writes
because [Cairn's palette initializer](../examples/cairn/mods/palette/main.luau#L63)
always set `open = false`. The app now retains the previous open flag on
live reload and starts closed on a persisted restore. The runtime
[already distinguishes these cases](../crates/moonframe-core/src/module.rs#L489).
No renderer-specific reopen command is needed. The earlier recordings
still verify with their own frozen snapshot.

The [host-only review](../crates/moonframe-providers/src/window_agent/proposal/module.rs#L105)
now splits into a pending decision holding the original captures and an
owned job. The host must independently trust the proposed whole file.
Only the job moves to the worker. The existing core snapshot supplies
the baseline and candidate VMs with the captured inputs. A worker can
reject a difference with `run_checked` but cannot replace a candidate
view. The matching single-use ticket reunites the result with the
original evidence. Approval still checks the loaded source and path,
every consumer, current state and freshly supplied disk bytes.
Publication checks the actual destination separately. The synchronous
convenience and the [named site and prefix path](../crates/moonframe-providers/src/window_agent/proposal/site.rs#L292)
use the same ticket. The latter retains its existing target, uniqueness
and allowed-difference checks. No new client operation or permission.

## Study design

Both [GPUI](../crates/moonframe/src/e2e/command_palette/worker.rs) and
[Rune](../crates/moonframe-rune/src/tests/command_palette/worker.rs)
run 1760 × 1080 test windows. Each opens a disposable, byte-for-byte
copy of the shipped Cairn shell, style, palette mod and eight required
components. The empty state is private. The trusted test host alone
selects the exact quoted label replacement. It captures only the mounted
palette and parent with their existing inputs. It requires unchanged
parent output and child output equal except for that one label.

The [driver](../crates/moonframe/src/e2e/palette_worker.rs) injects
three characters through the renderer's editor, picks the empty label
through the inspector and dispatches replay. After the worker starts,
the test injects a fourth character. The worker withholds delivery until
the input has settled. Approval must reject the changed revision with
`Stale`. Disk bytes must match the original. Three fresh picks then
exercise refusal, apply and an exact inverse after five more characters
of editor input. Both writes go through the commit worker and watcher.
The checks cover unchanged unsaved text in Luau state, the input node
and focused native editor, the new loaded source across consumers and
the unique clipped label in the settled draw. No command, provider session or OS keyboard participates.

The comparison uses the existing synchronous `mounted_review` and
new `worker_review` tests in fresh processes from the same debug
binary. Both use updated Cairn. The synchronous control supplies the
query via Luau messages and skips the stale trial. The worker test
also checks exact tree equality after normalizing one text node.
The tests use scripted decisions. The harness waits for channel
results between window updates and never holds the live workspace
during worker or receipt waits. A production integration would need
a completion wake. The study does not establish desktop presentation,
uninterrupted focus between observations or frame latency.

## Findings

All six [numbered pairs](../scripts/explorer/raw/worker-review/) passed.
The worker runs rejected six stale decisions and refused six valid
previews. All twelve worker writes preserved open state, focused input
and query at the checked draws, with fresh revisions and restored bytes
on undo. The twelve synchronous control writes also left the palette
open. They used the same updated initializer. Clipped text width changed
from 143 to 122 points and back on GPUI and from 137 to 118 on Rune.

| Debug wall time, median ms (min–max) | GPUI | Rune |
| --- | --- | --- |
| Synchronous capture and preview | 15.15 (8.19–131.73) | 16.53 (7.19–33.59) |
| Host capture and job preparation | 1.26 (0.49–12.34) | 4.15 (0.47–33.74) |
| Worker replay and validation | 13.04 (11.96–19.01) | 16.87 (11.59–24.85) |
| Host approval on writes | 0.62 (0.27–1.90) | 1.61 (0.19–7.50) |

Each of the first three rows pools the three non-stale phases across
three pairs per renderer. Approval uses the six actual writes per
renderer. Preparation starts after the inspector click and includes
parent capture. Four of eighteen host preparations exceeded 8.33 ms,
including one 33.74 ms Rune undo. Fifteen synchronous previews exceeded
that threshold. These small debug samples under concurrent build load
do not demonstrate a frame budget. In particular, Rune’s median undo
through the draw check was 336 ms with a worker and 334 ms synchronously.
The wall times include publication, watcher delivery and renderer
settling. The second pair ran the worker first, the others ran the
synchronous control first. The two additional pilot pairs stay separate.
A Rune pilot snapshot took 36.30 ms. GPUI's pilot stale interval through
the draw check reached 1.99 s.

The separately timed stale phase holds delivery until after input even
if replay finishes first. Five of six driver intervals overlapped worker
replay. One Rune input started after replay ended. These intervals
include test-window settling and GPUI inspector toggles, so they cannot
establish when a particular text event ran within a VM replay. All six
show an actual change to the editor while review was outstanding and
before the approval check.

## Reproduction

The offline command checks source hashes, trace order, dispositions,
revision changes, positive clipped bounds, field observations and
timing order. It cannot reproduce renderer behavior from a transcript.

```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
rail() {
  /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- timeout 270 "${@:2}"
}
tools=scripts/explorer/worker-review
raw=scripts/explorer/raw/worker-review
rail worker-offline python3 -B "$tools/verify.py" --snapshot "$raw/sources.json.gz" "$raw"/*-[123].json
rail worker-provider cargo test --locked --offline -p moonframe-providers --lib -- window_agent::proposal::module::tests window_agent::tests::site:: window_agent::tests::prefix::
rail worker-rune-build cargo test --locked --offline -p moonframe-rune --lib --no-run
rail worker-gpui-build cargo test --locked --offline -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging,studio --no-run
# Use the executable paths printed by the builds.
export dir=$(mktemp -d)
export gpui=target/debug/build/moonframe/4115900a41ef93d6/out/moonframe-4115900a41ef93d6
export rune=target/debug/build/moonframe-rune/d94de27cd5ca9a8a/out/moonframe_rune-d94de27cd5ca9a8a
rail worker-pairs bash -ec '
for i in 1 2 3; do
    for r in gpui rune; do
        flags=()
        if [ "$i" = 1 ] && [ "$r" = gpui ]; then flags+=(--snapshot "$dir/sources.json.gz"); fi
        if [ "$i" = 2 ]; then flags+=(--worker-first); fi
        python3 -B scripts/explorer/worker-review/record.py "$r" "${!r}" "$dir/$r-$i.json" "${flags[@]}"
    done
done'
rail worker-verify python3 -B "$tools/verify.py" "$dir"/*-[123].json
```
