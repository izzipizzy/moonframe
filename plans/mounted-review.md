# Reviewing Cairn’s mounted command palette

16 December 2026, working tree based on `3315d225`.

## Scope

[The project](../crates/moonframe/src/e2e/palette_mounted.rs#L34) copies the
[Cairn shell](../examples/cairn/main.luau), style, [palette mod](../examples/cairn/mods/palette/main.luau)
and eight shipped components byte for byte. The host opens the existing
`palette/command-palette#main` instance and supplies a search with no
matches. No other mods, user sessions, providers or command execution
participate. This is an isolated slice of an ordinary app.

[GPUI](../crates/moonframe/src/e2e/command_palette/mounted.rs) and
[Rune](../crates/moonframe-rune/src/tests/command_palette/mounted.rs) click
the clipped empty label in inspection mode. The picker captures the
component owner. There is no public action on this label, so the opaque
intent client cannot request this edit. The experiment uses the existing
host-only [ComponentReview](../crates/moonframe-providers/src/window_agent/proposal/module.rs)
for one trusted whole-file change. The only candidate replaces the quoted
display literal `"No matching commands"` with `"No commands found"`. The
documentation string remains unchanged. No production or client permission
changes.

The host grants the standard palette input `looks` and captures the parent
with its `acp` read (absent in this project). It checks every loaded
consumer at preview and approval. Both original and candidate replay in
isolated VMs. This synchronous preview borrows the workspace in a test,
so it is unsuitable for a production frame. The file decision, disk read,
worker publication and receipt wait run outside the workspace borrow.
The existing watcher performs full reload. Fresh captures check the
loaded bytes and both consumers again. The test checks the exact unsaved
query in state and the input node, including a longer query before a
fresh inverse review. The inverse uses a new inspector click and requires
the exact applied bytes. The shell receives Luau messages, with no OS
typing, focus test or desktop presentation measurement.

## Human decision

Use a new private host directory per request. The trusted relay writes
`live-decision.json` only on receiving a person's answer. Use the proposal
in the request and one of the strings `approve` and `refuse`. The request
covers a single disposable change per renderer and its automatic fresh
restoration. A refusal skips restoration. There is no permission to
change the checkout. The host trusts the relay and directory ownership.
The files cannot independently authenticate a person.

The [gate](../scripts/explorer/mounted-review/review.py) checks the current
request, all copied input hashes, exact decision shape and one exclusive
receipt per renderer and stage. Restore requires the approved candidate
hash and a different revision. Receipts record permission before commit.
Only the subsequent test trace shows whether publication, reload and draw
completed. Missing or invalid decisions stop a relay run. Scripted tests
run separately and require no decision file.

## Reproduction

```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
rail() {
  /Applications/Sheprd.app/Contents/MacOS/sheprd chat rail run --name "$1" -- timeout 270 "${@:2}"
}
tools=scripts/explorer/mounted-review
rail mounted-gate python3 -B "$tools/test_review.py" -v
rail mounted-rune-build cargo test --locked --offline -p moonframe-rune --lib --no-run
rail mounted-gpui-build cargo test --locked --offline -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging,studio --no-run
# Use the paths printed by the builds.
rune=target/debug/build/moonframe-rune/d94de27cd5ca9a8a/out/moonframe_rune-d94de27cd5ca9a8a
gpui=target/debug/build/moonframe/4115900a41ef93d6/out/moonframe-4115900a41ef93d6
out=$(mktemp -d)
for renderer in rune gpui; do
  rail "mounted-$renderer" python3 -B "$tools/record.py" "$renderer" "${!renderer}" "$out/$renderer.json"
done
rail mounted-verify python3 -B "$tools/verify.py" "$out"/*.json
gate=$(mktemp -d)
rail mounted-request python3 -B "$tools/review.py" request "$gate"
# Read live-request.json and await the human relay in live-decision.json.
# Run the following only after the reply exists.
for renderer in rune gpui; do
  rail "mounted-$renderer-relay" python3 -B "$tools/record.py" "$renderer" "${!renderer}" "$out/$renderer-relay.json" --relay "$gate"
done
rail mounted-relay-verify python3 -B "$tools/verify.py" "$out"/*-relay.json
```

The [negative test](../scripts/explorer/mounted-review/missing.py) creates a
request in a new directory and supplies no response. It expects the test
process to fail precisely at the decision gate with no receipt, write
report or draw report. The unit tests use synthetic decisions only inside
temporary directories. The offline verifier checks the complete positive
recordings and can read the exact sources in the bundle.

```bash
for renderer in rune gpui; do
  rail "mounted-$renderer-missing" python3 -B "$tools/missing.py" "$renderer" "${!renderer}" "$out/$renderer-missing.json"
done
raw=scripts/explorer/raw/mounted-review
rail mounted-offline python3 -B "$tools/verify.py" --snapshot "$raw/sources.json.gz" "$raw"/*-[123].json
```

## Findings

Three fresh debug processes per renderer ran at 1760 × 1080. All six
scripted sequences refused without writing, applied and restored the
original source. The query stayed at four bytes through refusal and apply.
Before undo it grew to nine bytes, and every undo captured a different
revision from the applied draw. All twelve reloads closed the palette.
The mounted query was intact before the harness sent Cairn’s ordinary
open message again. Once reopened, GPUI measured 143, 122 and 143 points
of clipped text width, and Rune measured 137, 118 and 137. This measures
inspector placements and settled, non-exiting Rune elements with positive
opacity. It does not establish uninterrupted visibility, caret preservation
or unobscured pixels.

| Median ms (range) | Refuse | Apply | Undo |
| --- | --- | --- | --- |
| GPUI | 8.2 (8.1–19.2) | 254.1 (249.5–262.8) | 250.5 (249.9–262.0) |
| Rune | 15.1 (14.0–16.0) | 41.0 (40.9–41.1) | 39.8 (39.8–43.4) |

The numbered [records](../scripts/explorer/raw/mounted-review/) contain
`through_draw_us` from after watcher installation to the label check.
This includes synchronous preview, scripted decision and, on writes,
worker and watcher waits, reopening and settling. Concurrent builds and
renderer-specific test clocks limit comparisons. Capture of the parent
and replay together took 4.8–18.3 ms, enough to exceed an 8.33 ms frame.
A live integration needs off-thread replay with a bound approval ticket.
Tests made no production timing changes.

The [request](../scripts/explorer/raw/mounted-review/request.json) was
issued for both copies. No human answer arrived during this study. Separate
`*-missing.json` runs reached the file gate on both renderers and stopped
before committing. Neither a human approval nor a human refusal has been
demonstrated. The [development notes](../scripts/explorer/raw/mounted-review/development.txt)
cover the failed pilots and the verifier correction. Keep pilots out of
the timing series. The source snapshot contains the eleven Luau files,
three Rust harness files and two recording scripts, alongside hashes of
the test binaries in each recording.
