# From a picked control to a saved source file

15 December 2026. Both renderers can open a real Luau file in the
shipped DevTools editor, preserve a newer draft during a save and
verify the saved bytes. The developer still initiates Save. A client
can discover and explain that control with a read grant.

## Where the boundary sits

1. The host authorizes a source request. [GPUI](save-gpui.md#file-worker)
   checks Developer Mode, the sender and app layers. [Rune](save-rune.md#enable-project-source-files)
   requires an explicit absolute project root and a file selected by
   inspection. Sealed Rune builds ignore the grant. The workspace
   [blocks direct messages](../crates/moonframe-core/src/workspace/messages.rs)
   from other mods to the privileged editor.
2. Each host starts a [worker](../crates/moonframe-providers/src/source_files.rs)
   on demand. One thread processes reads and saves in order. Requests
   and replies each have eight queue slots. If submission fails, the
   host returns an error with the request ticket immediately. A worker
   can wait for reply space. The UI never waits for a queue slot or a
   file operation. Each reply wakes the host without an idle timer.
3. [File operations](../crates/moonframe-providers/src/source_files/files.rs)
   require absolute paths under approved roots, a Luau extension and a
   1 MiB size limit. macOS and Linux use a checked directory handle
   and reject final symlinks. Other platforms use resolved paths.
   Saves use an exclusively created temporary file and rename it
   into place. GPUI directs bundled source edits to a user overlay.
   Separate workers can still overwrite one another's changes.
4. On wake the host checks the recipient again. The
   [editor](../app/mods/devtools/main.luau) matches both path and
   ticket. A path alone let the first read of A win after switching
   from A to B and back. Typing supersedes a pending revert. A valid
   save acknowledgment advances the baseline to the submitted text
   while retaining later typing. See the
   [editor cases](../crates/moonframe-core/src/view_access/tests/save.rs)
   and [worker cases](../crates/moonframe-providers/src/source_files/tests.rs).

### What happened after closing the editor?

The worker now emits a [save event](../crates/moonframe-providers/src/source_files.rs#L26)
with the editor's optional numeric ticket. The default observer writes a
debug trace. Hosts can use `SourceFiles::observe_saves` to collect events
on the worker thread. Keep callbacks short and independent of the window.
The observer sees no source text, file paths or error messages.

- A rejected submission returns an immediate error to the submitter.
- An accepted save that is still queued at close emits `Canceled`.
- Once the worker emits `Started`, expect `Written` or `Failed`. The
  `closed` field records whether the worker saw the session closed at
  completion. It cannot establish which side of the rename closed first.

The [close test](../crates/moonframe-providers/src/source_files/tests.rs)
holds a claimed write before filesystem access, queues a second save,
drops the service and then releases the first write. The first ticket
reports `Written { closed: true }`, the second reports `Canceled`, and
only the first draft reaches disk. Another test fills the reply queue
and checks that a failed write and every queued cancellation are still
observable without delivering replies to a revoked editor.

These receipts are local to the running process. A successful rename
does not certify durability, watcher reload or the pixels in a frame.

## What the client learned

The [stream test](save-session.md#finding-save-without-a-target) begins
with the protocol description and a trusted pick. With explicit action
access it asks for the picked catalog without supplying an owner.
The unique control declaring both write and reload explains that its
draft is clean. Invocation remains denied. The
[Inbox comparison](../scripts/explorer/window_session.py) also starts
with discovery and checks selection and stale revisions across processes.
The host still provides the approved edit and the client still needs
a rule for choosing among candidates.

## What changed in time

The worker moves the filesystem wait out of the event handler. In five
[GPUI trials](save-gpui.md#save-through-verified-file-bytes) the median
shortcut interval went from 4.115 ms synchronous to 4.220 ms through
worker completion and byte verification. Button medians were 4.308 and
4.859 ms. The builds differ in more than scheduling and the worker
endpoint includes verification. We have no evidence of a faster save.
[Rune](save-rune.md#headless-measurements) spent a median 0.013 ms
polling and submitting to a warm worker. From the same start, the wake
arrived after 0.287 ms. Those two intervals overlap.

For the inspection experiment each host alternated order in four warmup
pairs and sixteen measured pairs. Both arms load a fresh editor. The
enabled arm attaches a read-only WindowAgent, captures and discovers
before typing. The key interval ends at the first headless frame showing
the inserted character and Unsaved. Times are milliseconds.

| Host and raw samples | No agent | Attached | Median paired change |
| --- | ---: | ---: | ---: |
| [GPUI](save-gpui.md#first-dirty-frame) | 1.8055 | 1.839 | +0.0335 |
| [Rune](save-rune.md#paired-runs-with-and-without-inspection) | 1.491 | 1.426 | −0.004 |

The last column uses individual differences within each pair. Each host
uses its own unoptimized test harness. Compare settings within a row.
The setup through focus took an additional 1.271 ms in GPUI and
1.336 ms in Rune at the paired median, including capture and discovery.
Both use a warm process. Neither run measures physical presentation.

## After the rename

Both hosts now drive the actual filesystem watcher in a temporary
project. The median time to signal the worker result was 1.291 ms for
[GPUI](reload-gpui.md#raw-observations-on-macos-15-december-2026) and
2.142 ms for [Rune](reload-rune.md#wall-times). Most of the wait came
later. These are unoptimized tests with different harnesses.

- In five GPUI saves the median synchronous reload took 193.892 ms.
  The median event-to-reload wait was another 214.606 ms, including
  GPUI test scheduler parking. The production debounce is 120 ms.
- In eight Rune saves the frame containing the reload took a median
  189.211 ms. This includes the rest of polling and layout too.

The [paired release study](incremental-reload.md) found the catalogue
and rules consumed a median 90.55% of each full reload.
Shell-only edits now reuse them in [GPUI](incremental-gpui.md) and
[Rune](incremental-rune.md). The [review worker](patch-commit.md)
uses a separate one-shot path for disposable modules.
The [guest screen records](inspection-latency.md) cover a different
Explorer workload.
