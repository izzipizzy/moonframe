# Six more Luau pairs and an unfamiliar client

16 December 2026. The [earlier trials](framework-progress.md#what-the-authoring-trials-establish)
covered Files, Inbox, the palette and tabs. The six pairs below complete
the ten task categories. Each change fixes behavior in a prepared owner.
Creating an application from scratch and maintaining a large codebase
remain separate questions.

## What the authors received

Two fresh sessions received the same [brief](../scripts/explorer/authoring/controls/task.md)
and six starter files each in separate directories. Isolation relied on
instructions. We assigned three declarative starters to the first author
at random (search, dialog, tree) and reversed the assignment for the second.
The [generator](../scripts/explorer/authoring/controls/trial.py) kept the
control and rule the same. Each author had four minutes, with no checker
feedback before freezing the submission. Request to observed idle took
100 and 99 seconds respectively, including scheduling and observation.
These are session totals. Per-task times, exact token counts, allocations
and independent human review scores are unavailable.

All twelve original starters failed at least one check each. All twelve
first submissions passed strict analysis with zero diagnostics and passed
all fourteen interaction sequences. [Frozen programs and observations](../scripts/explorer/raw/authoring/controls-v1.json)
include the two notes, failures, hashes, input sequences, state, draws
and five reload samples per sequence. A [workspace runner](../crates/moonframe-docs/examples/owner_trials.rs)
uses real Luau components, semantic dispatch and queued messages. Replaying
the submissions reproduced every recorded draw. Focus here means the
requested state in the tree. This harness does not drive a native window.

| Task and assertion | Ordinary bytes | Declared bytes | Ordinary / declared reload ms |
| --- | ---: | ---: | ---: |
| Settings, managed policy blocks queued toggles | 882 → 1106 | 924 → 1117 | 31.328 / 22.283 |
| Table, checked IDs survive regrouping | 1462 → 1634 | 1504 → 1736 | 20.464 / 17.816 |
| Search, ignore stale replies after cancel | 1016 → 1334 | 1058 → 1376 | 21.788 / 17.247 |
| Dialog, dismiss only after failure | 1039 → 1317 | 1081 → 1387 | 19.240 / 26.722 |
| Dialog, successful submission restores focus | same | same | 19.430 / 16.744 |
| Tree, selection survives collapse and reordering | 1285 → 1515 | 1327 → 1570 | 18.846 / 21.516 |
| Editor, retain edits during an outstanding save | 1071 → 1303 | 1121 → 1353 | 14.759 / 24.806 |

Bytes cover the whole owner before and after. Each time is a within-process
median of five debug workspace reloads with the same component set. Other
builds were running. Do not rank the APIs by these timings. The useful
difference is what a client learns. Both styles enforced the rules at
dispatch. The declared controls also reported a bounded reason for their
availability. The ordinary controls exposed the disabled bit. Authors and
tasks repeat across the two arms. Across all ten pairs there were ten
author sessions, eight in the earlier trials and two here.

From the repository root, run the last command without `--replay` for
offline verification from the archive. Replaying needs the project,
the Luau analyzer installed by `just types` and the compiled example.

```sh
cargo build --locked -p moonframe-docs --example owner_trials
python3 -B -m scripts.explorer.authoring.controls.campaign --replay
```

## Could a new client undo the change?

A third session received only a [task](../scripts/explorer/authoring/client/task.md)
and one [example reply](../scripts/explorer/authoring/client/describe.json).
It wrote [this client](../scripts/explorer/authoring/client/client.py)
without a trial run in about 85 seconds. Each connection had twelve
requests. The [test host](../crates/moonframe-providers/tests/palette_review/independent.rs)
supplied the pick, scripted review, real file publication, workspace reload
and a new session for undo. This deliberately separates protocol discovery
from the [renderer journeys](authorized-edits.md).

* [First attempt](../scripts/explorer/raw/authoring/client-first.json).
  The client applied the label in ten calls. It stopped on the next
  connection's first reply. Undo disclosed the site but omitted the field.
  The host rejected the incomplete run.
* [Retry](../scripts/explorer/raw/authoring/client-retry.json).
  We added the same field to the undo offer and left the client unchanged.
  Both sessions finished in ten calls each. The host saw Schedule job,
  submitted a job and saw Queue task with one pending job after undo.
  Restored source bytes matched the original.

The [archive test](../scripts/explorer/test_benchmark_archive.py) compares
each loaded revision to the next public query. The client itself did not
make that comparison. Neither label appears in the wire records. The
client inferred intent from the key `schedule` and correctly declined
to claim that it could see the label. Draw was unobserved and presentation
unsupported. A host needs a way to attest the requested result without
exposing private text. A choice key alone cannot prove what will appear.

To replay, take the executable path for `palette_review` from the Cargo
artifact and supply a fresh output path. The driver writes failed attempts too.

```sh
cargo test --locked -p moonframe-providers --test palette_review --no-run --message-format=json
python3 -B scripts/explorer/authoring/client/run.py PATH_TO_EXECUTABLE NEW.json
```
