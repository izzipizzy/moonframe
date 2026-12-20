# Reviewing a shared Luau component at different scales

The experiment uses the shipped `conversation-list.luau`, its real avatar,
count bubble and stylesheet. The harness generates one or four independent
Luau modules and mounts them side by side in one 1760 × 1080 test window.
Each module constructs deterministic conversation data at load. The ordinary
list builds the whole column. The virtual list requests only its active
window, including overscan. The only persistent consumer state is a selection.
The data generator and the test driver are fixtures. No real mailbox,
remote agent, desktop input or user profile is involved.

## What the tests require

The shared trusted terminal controller runs over a private stream. The host
knows the exact set of consumers and grants no app inputs. It proposes the
component-wide change from “Draft: ” to “Unsent draft: ” and expects exactly
one draft per materialized tree. All other nodes must compare equal. The
window captures state and prepares the job. The worker replays the baseline
and candidate and checks the change. Completion wakes the window to recheck
the same consumers, loaded source and exact draws.

The test clicks row 3 in the last pane after preview. Approval must fail as
stale, the consumed ID must fail again and the disk bytes must stay intact.
A new preview and approval must write the exact candidate. Following a real
watcher reload, the last pane must still have row 3 selected. The test clicks
row 4 before requesting undo, refuses the earlier ID and checks that undo
needs fresh approval. A second watcher reload must restore the original bytes
and keep row 4 selected. Each checkpoint checks Luau state, semantic row
selection and the draft in every cached view. Multi-pane cases also deny
discovery with grants for only the first owner. The tests establish reload
and live state, without a presentation or human-review claim.

## How to read the data

Each sample is one successful preview followed by a stale, apply or undo
decision. Times are microseconds. The case label counts rows **per consumer**.
`visible_rows` counts the total materialized rows across consumers, including
overscan. It does not measure rows visible to a person.

- `capture` is the first window callback, from eligibility through job preparation.
- `collect` is the part spent on eligibility, revisions and component captures.
- `prepare` is the remainder of capture, including revalidation and freezing.
- `replay` includes both isolated VM evaluations and the host tree predicate.
- `complete` is the second window callback, including revalidation and any
  result disposal before it replies.
- `reply` is the elapsed time between issuing the preview command and receiving
  the ready line, including scheduling and the two wakes.

The approval decision, write, watcher reload and subsequent frames are outside
these timings. These are small debug samples on a shared development machine.
The 8.33 ms comparison is a reference for window work. Worker time and total
round trips do not directly consume the window frame budget.

## Engineering change

Baseline capture prepared a second deep clone of the checked tree for each
job. The worker also sent the entire candidate back to the window for a
local decision that used only its validated ticket. These costs grow with
the number of materialized nodes. The first GPUI dense four-pane pilot took
24.26 ms to capture, including 4.17 ms to prepare, and 3.47 ms to complete.

The optimized path shares the immutable, budget-checked copy with the worker
using `Arc<Node>`. The original live view and VM stay on the window. Local
review jobs drop the candidate on the worker after the predicate runs. The
ordinary view-bearing preview still returns its checked trees. The same
budget preflight, baseline equality, per-consumer replay, grant and revision
checks remain in place. Unit checks cover the shared reference, a worker
outliving the workspace, and a local result with no retained views. This
change does not alter the renderer or its regular draw path.

## Scaling results

The [full series](../scripts/explorer/raw/review-scale/summary.csv) includes
144 previews, six per renderer, build and case. Each group combines two
launches with three decisions per launch. The pilots are separate. Both hosts
materialized all rows in dense mode and 64 rows per consumer in virtual mode
for either 96 or 1,024 logical rows. The four-pane virtual case still had to
review 256 rows. These are median window capture times in ms for the new code.

| List | Consumers × logical rows | Materialized | GPUI | Rune |
| --- | ---: | ---: | ---: | ---: |
| Dense | 1 × 8 | 8 | 0.66 | 1.28 |
| Dense | 1 × 96 | 96 | 6.95 | 9.63 |
| Dense | 4 × 96 | 384 | 27.64 | 80.79 |
| Virtual | 1 × 96 | 64 | 5.05 | 11.87 |
| Virtual | 1 × 1,024 | 64 | 4.90 | 9.27 |
| Virtual | 4 × 1,024 | 256 | 16.87 | 30.85 |

The full series overlapped with builds and other work on this machine.
Four-pane dense capture changed from 49.83 to 27.64 ms on GPUI and from
33.82 to 80.79 ms on Rune. Collection alone increased from 27.53 to
69.10 ms on Rune while GPUI was linking. These figures cannot establish a
speedup or a renderer ranking. The second baseline GPUI dense four-pane
process reached the 18 s limit after the apply reload. We preserved its
partial output and substituted a complete run with the identical executable
and a 50 s limit (21.41 s elapsed). The substitution can bias this series.

### Alternating comparison

We repeated the four-pane dense case after the competing desktop measurement
finished, using the original four executables with their SHA-256 checked.
Each host ran baseline, optimized, optimized, baseline in separate processes,
Rune first, then GPUI. All eight processes passed. The
[24 previews](../scripts/explorer/raw/review-scale/repeat/samples.csv) are
separate from the full series. Each cell below gives the
[median in ms](../scripts/explorer/raw/review-scale/repeat/summary.csv) of
six previews. The component medians need not sum to the total median.

| Stage | GPUI before | GPUI after | Rune before | Rune after |
| --- | ---: | ---: | ---: | ---: |
| Capture | 21.46 | 20.52 | 28.56 | 21.32 |
| ↳ Collect | 17.97 | 19.23 | 23.54 | 20.12 |
| ↳ Prepare | 3.48 | 1.24 | 5.01 | 1.29 |
| Worker replay | 154.66 | 165.28 | 203.89 | 165.29 |
| Complete | 2.31 | 1.24 | 2.31 | 1.21 |
| Command to reply | 178.10 | 187.79 | 234.64 | 187.90 |

The two stages targeted by the change got cheaper on both hosts. All
optimized preparation samples were below all baseline preparation samples
on their respective hosts. The GPUI end-to-end median increased and the
Rune median fell. With only two launches per arm, warmup and system load
can outweigh the local savings.

**All 24 captures exceeded 8.33 ms.** Collection dominates the remaining
window cost. It includes the first deep copy and a budget check that writes
the tree's debug representation into a bounded byte counter. This experiment
does not distinguish their individual costs. Time those separately before
changing how the bound is enforced. The first copy and its budget check
are unchanged.

## Reproduction

The tests are opt-in. On the shared macOS checkout at 3315d225 plus ongoing
changes, we built debug lib-test executables separately with the following
commands and copied each executable to a fresh arm-specific path before
another build could replace it.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked --offline -p moonframe-rune --lib --no-run -j 2
cargo test --locked --offline -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging,studio --no-run -j 2
```

Focused regression checks passed for 58 core and provider tests (one manual
benchmark ignored), and both Cairn and Inbox on each optimized test host.

```sh
cargo test --locked --offline -j 2 -p moonframe-core -p moonframe-providers --lib -- workspace::capture:: window_agent::proposal::module::tests --test-threads=1
"$RUNE" interactive::interactive_review --test-threads=1
"$GPUI" interactive::interactive_review --test-threads=1
```

Run the checks from the repository root. `RUNE` and `GPUI` below denote
the two executable paths Cargo printed, not desktop apps. Use an empty
output directory. The harness runs each scenario in its own process,
with a forward and reverse pass. To collect just one scenario use
`--repeat 1 --cases dense-96-4` with a separate arm name.

```sh
S=scripts/explorer/review-scale
D=$(mktemp -d)
python3 -B "$S/record.py" rune optimized "$RUNE" "$D"
python3 -B "$S/record.py" gpui optimized "$GPUI" "$D"
python3 -B "$S/verify.py" --directory "$D" --arms optimized --write
```

The historical baseline uses the same commands with `baseline` and the
earlier code. The gzip snapshots are selected input texts, including the
component, host adapters, core capture and controller. They are not full
workspace backups. Each JSONL header binds its input hashes and executable
SHA-256. A 50-second retry for failed processes only can be recorded with
`python3 -B "$S/retry.py" "$D/baseline-gpui.jsonl" "$GPUI"` using the
identical original binary. The checker rejects any mismatch or extra
replacement. The original record stays intact.

For offline replay of [the saved study](../scripts/explorer/raw/review-scale),
the snapshot mode works independently of later changes to these inputs.
The default mode additionally compares the optimized inputs to disk.

```sh
S=scripts/explorer/review-scale
(cd scripts/explorer/raw/review-scale && shasum -a 256 -c SHA256SUMS)
python3 -B "$S/verify.py" --snapshot
python3 -B "$S/verify.py"
python3 -B "$S/test_verify.py"
python3 -B "$S/repeat.py"
```

To rerun the alternating comparison with the original four binaries in
`$B`, copy the saved top-level JSONL and gzip inputs to a fresh directory
`$D`. Run `python3 -B "$S/repeat.py" --directory "$D" --binaries "$B"`.
It checks the SHA-256 of each executable named `{baseline,optimized}-{gpui,rune}`
against the corresponding full series header and creates new files in
`$D/repeat`. The executables themselves are local build artifacts. Rebuilding
from source requires recording new full series headers first.
