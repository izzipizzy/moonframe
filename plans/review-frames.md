# A reviewed hint in two headless native frames

On macOS both hosts showed the approved semibold hint in their first
editor frame after reload. When a second writer replaced the source
after a successful commit, both showed bold instead. A replacement
before commit produced the same bold frame with a different receipt.

## What the tests exercise

The [shared fixture](../crates/moonframe/src/e2e/devtools_save/fixture.rs)
uses the shipped DevTools module in a private temporary tree. A small
shell gives the Source editor a real file to read. Each host starts its
usual editor, picks the DevTools owner, installs read-only action access
and inspection, and grants one [hint proposal](reviewed-edits.md).
The test client discovers the disabled action, queries it and explains
the clean state at that revision. It requests the offered
`hint_semibold` token. The protocol carries no file path, source text,
approval or replacement program.

The trusted test driver checks the entire proposed edit, approves it
against a fresh read, and lets the installed window drain the decision.
It starts the real host watcher and sends the retained patch to
[`commit_reviewed`](patch-commit.md). The temporary project is the only
write destination. The foreground loop stays parked while the worker
returns and the driver checks disk. Only the watcher triggers reload.

| Case | Driver action | Worker receipt | Loaded and drawn hint |
| --- | --- | --- | --- |
| Approved | Check the committed bytes | Success | Semibold, 600 |
| Conflict | Atomically install bold after approval and before submission | Conflict | Bold, 700 |
| Replaced | Verify the successful semibold write, then atomically install bold before reload | Success | Bold, 700 |
| Denied | Authorize a different owner at submission | Denied | Original bytes and existing regular frame, 400 |

In the denied case the test checks the unchanged file and loaded tree.
It does not wait for a notification or count an existing frame as a new
one. In each writing case the old tree still had no explicit weight
after the receipt. After reload the fixture checks the source path,
successful load and the single hint's explicit weight.

## Native observations

The hint string stays identical in all versions. Neither host exposes
font weight through its normal inspection record. Both probes are
test-only and restricted to that hint in DevTools.

- [GPUI](../crates/moonframe/src/e2e/devtools_save/review.rs) records
  the active font weight and child bounds at [text prepaint](../crates/moonframe/src/render/elements.rs#L530).
  The test checks the initial 400, clears the observations before commit,
  waits for the actual module path and the host's debounced reload report,
  and requires exactly one new inspector frame and one hint observation.
  The line must be fully inside both the content mask and the viewport.
- [Rune](../crates/moonframe-rune/src/tests/save/review.rs) retains the
  weight passed to [the native text element](../crates/moonframe-rune/src/render/leaves.rs#L111)
  as trace metadata on that element. The main runtime consumes the real
  watcher wake. After its first commit the separate editor still reports
  400. On the editor's next commit the test requires a single non-exiting
  hint with positive opacity and visible area, carrying the expected
  weight. It also checks the original editor contents and clean action.

These are headless prepaint and committed element observations. They do
not establish the selected font face, rasterized glyphs, display time
or a physical screen pixel. The native tests use in-process clients and
a scripted host decision. The [separate-process trial](review-session.md)
exercises the pipe and interactive approval boundary.

## Raw observations on macOS, 15 December 2026

One unoptimized run of each Save suite on a shared machine. Numbers are
elapsed microseconds from just before the conflicting write in Conflict,
or immediately before submission in the other cases. The receipt time
includes worker startup and scheduling. An OS event can arrive before
the receipt and multiple writes can coalesce.

| Host | Case | Receipt | Watch | Begin | End | Observed | Frame | Weight |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| GPUI | Approved | 2491 | 11847 | 218541 | 398791 | 400118 | 21 | 600 |
| GPUI | Conflict | 702 | 10543 | 220713 | 394922 | 396231 | 21 | 700 |
| GPUI | Replaced | 7538 | 10015 | 216803 | 494837 | 496317 | 21 | 700 |
| GPUI | Denied | 38 | | | | | | |
| Rune | Approved | 3337 | 6401 | 6461 | 275697 | 276708 | 6 | 600 |
| Rune | Conflict | 6593 | 11312 | 13612 | 244031 | 244994 | 6 | 700 |
| Rune | Replaced | 1873 | 12057 | 12081 | 220826 | 221897 | 6 | 700 |
| Rune | Denied | 210 | | | | | | |

The focused GPUI repeat below recorded a watcher event **124 µs before**
the successful receipt in Replaced. The driver still verified semibold
on disk at receipt and installed bold before the reload began. This
illustrates why the event alone cannot identify the displayed version.

| Case | Receipt | Watch | Begin | End | Observed | Frame | Weight |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Approved | 16765 | 18547 | 232651 | 526356 | 527648 | 21 | 600 |
| Conflict | 3761 | 11184 | 228654 | 484560 | 488728 | 21 | 700 |
| Replaced | 12846 | 12722 | 240534 | 599895 | 601305 | 21 | 700 |
| Denied | 26513 | | | | | | |

GPUI recorded a fully visible line at (1515, 1044), size 208 × 19.5,
in a 1920 × 1080 viewport. Rune recorded (59, 684), size 174.14063 × 20
in the 1080 × 720 editor. Bounds were identical across the three cases
observed after reload in each host. Geometry alone would miss the edit.

GPUI's watch time is the matching file callback. Begin and end surround
the full reload. Observed is the return from draining the executor.
Rune's watch time is the watcher wake. Begin and end surround the first
main runtime frame. Observed is the end of the first editor frame.
The frame numbers count inspector frames and editor commits respectively.
These endpoints differ, and [GPUI test scheduling](reload-gpui.md) also
affects debounce timing. The table is a correctness trace.

The first GPUI attempt timed out waiting for the canonical path. On this
Mac the watcher reported the registered `/var` path while the worker
required the canonical `/private/var` root. The test now uses the exact
registered spelling for events and canonicalizes only for submission.
Both tests move the finished fixture into place before watching so late
setup writes cannot masquerade as a module change.

## Reproduce

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo test --locked -p moonframe --lib --no-default-features \
  --features markdown,alacritty,docs,messaging,studio \
  -- e2e::devtools_save::review --nocapture --test-threads=1
cargo test --locked -p moonframe-rune --lib \
  -- tests::save::review --nocapture --test-threads=1
```
