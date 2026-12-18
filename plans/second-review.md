# A second app for trusted editing

On 16 December 2026 we ran the original [Inbox shell and mod](../crates/moonframe-app/examples/window_agent)
with their shipped virtual conversation list on both GPUI and Rune. The host
offered one reversible source change. Each draft preview starts with
“Unsent draft: ” instead of “Draft: ”. **The edit applies to every draft
rendered by this component in the temporary project.** The bundled Inbox
has one draft among ten synthetic conversations. Picking another conversation
changes the state under review. It does not narrow the source change to a row.

## Try it

From a trusted terminal with a display, launch either package. Select a
package explicitly because both packages use the same example names.

```sh
cargo run --locked --offline -p moonframe --no-default-features --features markdown,alacritty,docs,messaging,studio --example inbox_review -- --no-user
cargo run --locked --offline -p moonframe-rune --example inbox_review -- --no-user
```

Use ordinary row clicks. The existing “Pick conversation” button starts
inspection and is unnecessary. Enter decisions in the launching terminal.
Use the ID actually printed, waiting for each response.

1. Select row 2. Enter `preview`, then `decline 1`. The original prefix remains.
2. Enter `preview`. Click row 3. Enter `approve 2`. The new selection makes
   the approval stale.
3. Enter `preview`, then `approve 3`. After the watcher reloads, enter
   `status` and expect `loaded applied`. Row 3 stays selected. The prefix
   changes on row 2.
4. Click row 4 and enter `undo`. Read the reverse preview. Enter `approve 4`.
   After reload, `status` reports `loaded original`. Row 4 stays selected.

The two [example policies](../crates/moonframe/examples) supply embedded
source, a unique literal, grants and a tree check to one
[controller](../crates/moonframe/examples/review/controller.rs). Inbox grants
the inbox owner with no app inputs. The worker requires exactly one change
to a draft-class text node in this captured list window. It compares the full
tree including the message suffix, selection and action bindings. The
terminal describes component scope and prints public prefixes only.
No new provider, window-agent method or permission was added. The trusted
launch terminal controls the decisions, including any redirected stdin.
The examples accept no source or path from that terminal. Each launch makes
a new temporary copy. Use `cairn_review` for the [palette journey](interactive-review.md).

The controller still uses the window wake queue for capture, completion,
approval and load checks. The worker handles terminal and filesystem I/O
and both isolated VM replays. A write receipt precedes watcher verification.
Undo takes a fresh snapshot and a fresh decision. The examples have no
durable cross-launch history or remote approval endpoint.

## What we observed

All 16 numbered app journeys passed. Each of four runs per renderer launched
both tests from one debug test binary, in separate processes with alternating
app order. The Inbox harness used actual row clicks through each renderer,
the real line reader and writer over a private Unix stream, and two watcher
reloads. It checked disk bytes, Luau state, the unique selected action and
the full drawn draft text. Recorded selections were 2, 3, 3, 4, 4 across
decline, stale approval, apply, fresh undo preview and restored source.
Missing selection, premature undo, wrong IDs and reuse of consumed approvals
all failed closed. Cairn retained its focused query through both reloads.

Median microseconds for 16 successful preview replies per cell follow.
Each journey contributes three forward previews and one reverse preview.

| Host | App | Window capture | Worker replay | Terminal round trip |
| --- | --- | ---: | ---: | ---: |
| GPUI | Inbox | 494.3 | 3751.6 | 4486.5 |
| Rune | Inbox | 468.2 | 3544.6 | 4194.5 |
| GPUI | Cairn | 416.8 | 3230.7 | 3903.0 |
| Rune | Cairn | 390.4 | 2987.5 | 3552.0 |

Capture times the window callback from eligibility through snapshot preparation.
Replay times the worker's isolated evaluations and expected tree comparison.
Round trip starts before writing the command and ends after reading the ready
line. It includes scheduling, worker and completion validation. Independent
medians need not add up. The largest observed capture was 650.3 µs.
This small debug sample cannot establish a frame budget for larger apps.
Costs exclude operator time, publication, reload and presentation. These
were scripted test windows. Desktop evidence belongs to the separate guest
run. No human-decision or scanout claim follows from these tests.

## Replay and reproduce

The [raw directory](../scripts/explorer/raw/second-review) contains the
[numbered summary](../scripts/explorer/raw/second-review/summary.csv), full
transcripts, selected input snapshots and build hashes. Run from repository root.

```sh
S=scripts/explorer/second-review
(cd scripts/explorer/raw/second-review && shasum -a 256 -c SHA256SUMS)
python3 -B "$S/verify.py" --snapshot
python3 -B "$S/verify.py"
python3 -B "$S/test_verify.py"
python3 -B scripts/explorer/interactive-review/verify.py --snapshot
```

The first Rust test builds failed on a missing mutable closure binding.
The first summary command omitted a Python import. Both failures are retained.
The first successful pair per renderer is a pilot. Workspace Clippy later
found the controller was compiled twice per test crate. We moved the imports
to the example and test crate roots. The numbered runs retain their original
snapshot. The two extra `*-wired.json` pairs verify the final imports with
`sources-wired.json.gz`. Both passed and are excluded from the summary.
The verifier compares each series against its own snapshot. Without
`--snapshot` it also compares the latest selected inputs to the working tree.
These are selected source texts and executable digests, not a complete build
environment. The offline tests corrupt recorded events in memory to check
rejection of altered scope, stale decisions, load, timing, selection and undo.

To reproduce the measured sequence with a fresh directory, use Cargo's
printed lib-test executable paths as GPUI and RUNE. The original run used
the shared 3315d225 checkout plus prior local changes on macOS.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked --offline -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging,studio --no-run -j 2
cargo test --locked --offline -p moonframe-rune --lib --no-run -j 2
D=$(mktemp -d)
S=scripts/explorer/second-review
python3 -B "$S/record.py" gpui "$GPUI" "$D/gpui-1.json" --snapshot "$D/sources.json.gz"
python3 -B "$S/record.py" rune "$RUNE" "$D/rune-1.json"
for i in 2 3 4; do
    if [ "$i" = 3 ]; then
        python3 -B "$S/record.py" gpui "$GPUI" "$D/gpui-$i.json"
        python3 -B "$S/record.py" rune "$RUNE" "$D/rune-$i.json"
    else
        python3 -B "$S/record.py" rune "$RUNE" "$D/rune-$i.json" --cairn-first
        python3 -B "$S/record.py" gpui "$GPUI" "$D/gpui-$i.json" --cairn-first
    fi
done
python3 -B "$S/verify.py" --directory "$D" --write-summary
```

The final focused test runs replaced `--no-run` with
`interactive::interactive_review -- --test-threads=1` after the Cargo options.
Both packages also built `--example cairn_review --example inbox_review` with
the launch features above. All four passed `--no-user --check`. Before the
wiring cleanup each rejected absent flags, `--no-user --foreground` and
`--no-user --user` with exit status 1.
