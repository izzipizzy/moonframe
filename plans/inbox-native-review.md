# Two Inbox panes under one reviewed edit

Both independent submissions hid both draft previews on the first headless
frame after the file watcher reloaded the component. Undo restored the
**newer** left draft and the unchanged right draft. Neither reload sent
another open request. The five focused tests passed on macOS.

| Observed stage | Left, selected a | Right, selected b |
| --- | --- | --- |
| Initial | Draft: Private left | Draft: Private right |
| Apply, first and settled | Unsent draft | Unsent draft |
| Left topic advances from 1 to 2 | Unsent draft | Unsent draft |
| Undo, first and settled | Draft: Newer left | Draft: Private right |

The other visible previews stayed `You: On my way` and `Bring lunch`.
A third row with a draft flag and no preview remained empty in both view
trees. Right stayed on topic revision 7. Each pane retained its own selection
and all three `inbox.open` targets, even though both use IDs a, b and c.

## What ran

The [shared fixture](../crates/moonframe/src/e2e/inbox_review.rs) extends
[the conversation experiment](live-conversation.md) with a draft on each
selected row. The right draft is also marked outgoing. The fixture uses
the same state-preserving owner twice, in separate mods. Both import one
temporary copy of `components/conversation-list.luau`. It copies the avatar,
count bubble and stylesheet too. The fixture builds the two source pairs
from the [pinned starter](../scripts/explorer/authoring/inbox-starter.luau).
A GPUI test checks the SHA-256 of all four strings against the
[authoring archive](../scripts/explorer/raw/authoring/inbox-attempts-v1.json).

Each publication gets a fresh isolated workspace with the proposed source,
current synthetic feeds and selections. The driver verifies its views and
intercepts its two expected requests. Each live owner can be captured with
only its own topic grant. Removing that topic fails. The driver replays
both current draws and checks the candidate against each owner's captured
inputs. The host approves both draws together with `ComponentReview` and
submits the result to `commit_reviewed` for `component:conversation-list`.
The test waits for the worker receipt and checks the complete file bytes.
Only the real watcher drives live reload. Undo repeats the review in
reverse after publishing newer data to the left topic. No test writes to
the deployed app or accepts client source.

- [GPUI](../crates/moonframe/src/e2e/inbox/review.rs) clicks each pane,
  checks the exact native provider deliveries and sends a shell marker
  to each provider queue after undo. Both markers must arrive next, so a
  queued duplicate cannot pass just because its worker is slow. A passive
  paint callback reads the inspector's prepaint records for the exact frame
  after the watcher's last pre-reload frame. It checks ownership, positive
  size and containment in the pane and viewport. Apply observed frame 6
  after 5 and undo observed 16 after 15 for both submissions.
- [Rune](../crates/moonframe-rune/src/tests/inbox/review.rs) clicks the
  conversation names, verifies and drains the initial outbox, then checks
  for an empty outbox through both changes. The watcher must queue a full
  reload. The first frame after its wake must increment the commit count
  by one. The test checks active element text and CPU glyph instances at
  1× scale, then steps 30 frames at 1/60 s each to observe settled layout.

## Why the first Rune undo looked short

The initial check counted glyph centers only inside the current text
element. Both submissions failed on the first undo. A
[diagnostic run](../scripts/explorer/raw/live/inbox-native-rune-pilot-v1.log)
showed that the element bounds were still expanding from 83 points.
The final test measures the whole preview line inside its pane and the
element separately, respecting each glyph's own clip in both counts.
On first undo, 11 of 15 left glyph centers and 13 of 18 right centers
fell within the moving bounds. All 15 and 18 were on their respective
lines inside their clips. At rest the bounds reached 109 and 121 points
and contained every center. On first apply each draft already had 11
glyphs on its line. The counts use these ASCII strings with spaces excluded.

## Measurements

One unoptimized run per host and submission, in microseconds from the
start of isolated preview through the first native observation. These
include file events and host scheduling. They are single observations
under concurrent development load, unsuitable for ranking the submissions.

| Host | Submission | Apply | Undo |
| --- | --- | ---: | ---: |
| GPUI | Ordinary | 411738 | 352639 |
| GPUI | Declarative | 389985 | 367156 |
| Rune | Ordinary | 139537 | 172079 |
| Rune | Declarative | 157499 | 141955 |

The [GPUI log](../scripts/explorer/raw/live/inbox-native-gpui-v1.log) and
[Rune log](../scripts/explorer/raw/live/inbox-native-rune-v1.log) retain the
test observations and summaries. Each `inbox_native_us` row gives host,
submission, change and five cumulative times. They mark driver return
after receipt and disk verification, watcher event or wake, reload or
frame start, first observation and settlement. GPUI also records reload
end, outcome and preceding inspector frame. A watcher can fire before
the worker returns. Each `inbox_native` row gives host, submission, phase,
sample, inspector frame or Rune commit counter, and snippets in pane order.
GPUI records widths. Rune records tuples of width, centers inside the
element and centers on the line.

The tests supply synthetic topic data directly. They cover the bounded
conversation list and two loaded owners. Screen pixels, physical display
latency, real message services, inline lists and row reuse remain unmeasured.

## Reproduce

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe --lib --no-default-features \
  --features markdown,alacritty,docs,messaging,studio -- \
  e2e::inbox::review:: --nocapture --test-threads=1
cargo test --locked -p moonframe-rune --lib -- \
  tests::inbox::review:: --nocapture --test-threads=1
```
