# Two independent Files submissions

**Both first recorded submissions passed the behavioral checker.** Each
author also explained why a row could be highlighted for two different
reasons. This is one attempt per source form on one task. It provides
no basis for ranking the forms by difficulty or speed.

These runs on 15 December 2026 followed the [mechanical controls](authoring-trials.md).
The [attempt record](../scripts/explorer/raw/authoring/files-attempts-v1.json)
contains the common baseline inspection, each submitted explanation,
exact unified source diff, SHA-256 hashes, original checker result and
elapsed times. The control data remains separate.

| Recorded measure | Ordinary | Declarative |
| --- | ---: | ---: |
| Author inspections | 1 | 1 |
| Submissions / subsequent submissions | 1 / 0 | 1 / 0 |
| First recorded check | Pass | Pass |
| Launch marker to check entry | 80.606571 s | 72.626045 s |
| Component bytes, before → after | 13,189 → 13,240 | 13,284 → 13,286 |
| Diff hunks | 3 | 1 |
| Added / removed source lines | 3 / 2 | 1 / 1 |
| Net source bytes | +51 | +2 |
| Explanation bytes | 2,038 | 1,454 |

The runner's `inserted_bytes` and `replaced_bytes` describe one contiguous
span after dropping the common prefix and suffix. For the ordinary edit
that span includes thousands of unchanged bytes between the three hunks.
The table counts actual changed lines. Neither measure counts keystrokes
or tokens.

## What the sessions establish

Two fresh ACP sessions used GPT-6.3-Astra with High reasoning on the
same machine. Each received one generated project, the same [task](../scripts/explorer/authoring/task.md),
four minutes, up to three submissions and the same two verification
commands. The instructions required inspection before editing and a
submission before corrections. Isolation relied on instructions. Access
to other files was not technically prevented. Both projects already
contained a measurement cap of 240 and exposed their source form.

The coordinator identified the first recorded inspection per arm as a
setup check and the second as the author's. All four results were
byte-identical. The wrapper recorded one successful check per arm and
copied the project before running it. The checker read the working
project. Rechecking the saved snapshots reproduced every result field
except timings. The records cannot establish how many edits or local
corrections preceded submission.

Elapsed time is the first check's wall-clock timestamp in nanoseconds
minus that arm's start marker. The wrapper took its timestamp before
copying or checking the submission. Both intervals include session
startup, permission prompts resolved externally and a wrapper repair.
An initial temporary-directory path check exited with code 2 before
logging. Authors were told to retry if necessary. The logs cannot count
those unrecorded calls. Neither interval isolates editing time. The
runner's internal nanosecond timings cover only program execution.

## Software review of the submissions

The pinned starter's highlight rule uses a matching relative path and
root when there is no cursor. Down moves the filter's cursor without
changing the selected file. While that cursor exists, its index controls
the highlight. Both explanations correctly separate what they read in
the source from what they saw through inspection. Both inspection paths
reported `selected = true`, `tree-selected`, a read of `files` and line
230. Neither revealed the predicate branch or the winning style. Both
authors correctly qualified the declared background and the limits of
the focus and scroll evidence.

- **Ordinary.** The author introduced `SIZE_MIN_WIDTH` and used it for
  the measurement cap and the inclusive visibility test. The two sites
  now share one threshold. The extra line shifts the recorded row from
  line 230 to 231. The explanation explicitly attributes 230 to the
  original observation.
- **Declarative.** The author changed the frozen column declaration's
  minimum from 0 to 240. The existing formatter and consumer stayed
  intact. The measurement cap remains a separate literal. A future
  increase of the minimum would need a corresponding cap adjustment.
  The row remains on line 230.

Both edits preserve the framed-pane guard, missing-size handling and
the label/spacer condition. Neither touches input IDs, update logic,
selection migration or list identity. Only the component and the new
explanation differed from each regenerated project. Each check compared
15 public trees, hid sizes at reload at 239 and observed sizes at 240
and 241. The same anchored list window, selection, navigation and
intercepted provider request survived. These are core checks with
synthetic inputs. The [native follow-up](files-native-review.md)
checked focus, scroll and clipping with the exact submissions. Physical
presentation remains unmeasured. No human review, independent
token counts, allocation measurements or correction-cost estimates
are recorded.

## Reconstruct the submissions

From the repository root, build with
`cargo build --locked --release -p moonframe-docs --example files_authoring`.
The following replay uses Bash, jq, shasum and patch. It operates on
fresh temporary projects. The retained results include the original
timings, which are excluded from the replay comparison.

```bash
set -eu
runner="${runner:-target/release/examples/files_authoring}"
data=scripts/explorer/raw/authoring/files-attempts-v1.json
work="$(mktemp -d)"
for arm in ordinary declarative; do
  dir="$work/$arm"
  "$runner" prepare "$arm" "$dir" >/dev/null
  file="$dir/mods/explorer/main.luau"
  get() { jq -j --arg arm "$arm" ".attempts[\$arm].$1" "$data"; }
  hash() { shasum -a 256 "$1" | cut -d' ' -f1; }
  test "$(hash "$file")" = "$(get starter_sha256)"
  "$runner" inspect "$dir" >"$work/inspect.json"
  test "$(hash "$work/inspect.json")" = "$(jq -r .baseline_inspect_sha256 "$data")"
  get unified_diff >"$work/change.diff"
  patch -s -F 0 "$file" <"$work/change.diff"
  get explanation >"$dir/EXPLANATION.md"
  test "$(hash "$file")" = "$(get submission_sha256)"
  test "$(hash "$dir/EXPLANATION.md")" = "$(get explanation_sha256)"
  "$runner" check "$dir" >"$work/actual.json"
  jq -S 'del(.timing)' "$work/actual.json" >"$work/actual"
  jq -S --arg arm "$arm" '.attempts[$arm].result | del(.timing)' "$data" >"$work/expected"
  cmp "$work/expected" "$work/actual"
  echo "$arm verified"
done
```
