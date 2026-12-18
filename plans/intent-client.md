# Can a client verify an edit with opaque choices?

16 December 2026, starting at `3315d225`. A [previous client](owner-trials.md#could-a-new-client-undo-the-change)
guessed what the key `schedule` meant. In a [fresh attempt](../scripts/explorer/authoring/intent/client.py),
the same user goal worked with either opaque key. The client also declined
the edit when it had no way to choose. This narrows the evidence gap
between knowing that something loaded and identifying which change loaded.

## Setup

A new session had a [brief](../scripts/explorer/authoring/intent/task.md)
and the [public discovery reply](../scripts/explorer/authoring/intent/describe.json)
from the first configuration. Its directory contained no project files.
Isolation was by instruction. The requested task was to describe submission
for a later time, without revealing either source string. The participant
had three minutes and no test feedback. It finished within 62 seconds
of request, including launch and observation of idle. We kept its first
submission verbatim. No corrections or second author were needed for
these four cases.

The [host](../crates/moonframe-providers/tests/palette_review/independent.rs)
ran a fresh process for each row with the same disposable Luau component,
real provider requests and a scripted pick and approval. The host used
the existing review worker to check all consumers, write the approved
bytes, reload and verify the component. The client could ask at most
twelve questions per session. The [recording](../scripts/explorer/raw/authoring/intent-v1.json)
retains every request and response, submitted answer, executable hash,
input hashes and host exit status.

| Public offer | Requests | Host observation | Client conclusion |
| --- | ---: | --- | --- |
| Later maps to c1 | 6 | Correct replacement loaded | Verified |
| Later maps to c9 | 6 | Correct replacement loaded | Verified |
| Keys without descriptions | 1 | No proposal, file unchanged | Declined |
| Live update after load | 5 | Loaded, then another job submitted | Stale, unverified |

In the last case we sent a real Luau message after the load and before
the client read its receipt. The file changed and the job count rose.
The stale reply omitted confirmation. An unverified result cannot justify
automatically repeating a write.

## What the evidence means

The client checks discovery, picked identity, request shape, proposal
receipt and the intent confirmed by the host. It then queries the same
action and ID on the loaded revision. Each successful reply still reports
an unobserved draw and unsupported presentation. The public description
is a statement by a trusted host. It does not verify natural language
equivalence, the exact displayed string, the behavior of submitting a
job or what a person saw. The author matched the sample description
literally after normalizing case. Both choices remained available and the
public wording stayed the same while the keys switched. One submission
does not establish general discoverability across languages or apps.

## Reproduction

Run from the project root on macOS or Linux. Choose the test executable
for `palette_review` from the Cargo output and a fresh JSON destination.
The [archive test](../scripts/explorer/test_benchmark_archive.py) independently
checks the frozen run against the public contract, including the stale
reply, original and loaded revisions and absence of private labels.

```sh
cargo test --locked -p moonframe-providers --test palette_review --no-run --message-format=json
python3 -B -m scripts.explorer.authoring.intent.trial PATH_TO_EXECUTABLE NEW.json
python3 -B -m unittest discover -s scripts/explorer -p test_benchmark_archive.py -k intent_client
```
