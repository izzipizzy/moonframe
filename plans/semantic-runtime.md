# Moonframe as a live development environment

Decision record and research plan, December 2026. The first proving ground is
the built-in Explorer on GPUI and Rune. Keep Luau, push its declarative API
and keep both renderers usable. Finder is a reference for responsiveness,
keyboard use, legibility and predictable navigation. The product is the
framework. The [current assessment](framework-progress.md) checks the
seven recommendations against working code and the [client audit](agent-audit.md).
The sections below preserve the design decisions and earlier experiments.

## Why this is worth building

A person should be able to point at a working app, ask why it behaves as it
does, try a change on real inputs and keep or undo the result. An agent can
bridge the gap between a person's request and changing the program. The same
machinery should help an engineer understand bad layout or an expensive frame.
A developer can enable the environment inside the app. A shipped app decides
which operations it offers and can leave development tools out entirely.

The original question about fast, well-loved desktop frameworks led to Qt
Widgets for maturity, FLTK for low overhead, Dear ImGui for simplicity,
AppKit for desktop integration and GPUI for GPU rendering in Rust. Slint
deserves study for its declarative language and range of render targets.
Repository stars, contributor counts and a short sample of online sentiment
cannot measure active users, sustained performance or twenty years of
developer satisfaction. Evaluate the experience directly.

The earlier discussion favored Qt as the mature all-round choice. It reported
roughly 25,000 stars for Slint, 321 contributors, 129 active contributors in a
year, 3,212 dependent repositories, 21,562 commits and 1,100 forks. These
are historical figures from that conversation, unverified here. The number
of developers using Slint is unknown. Its embedded targets and support for
software rendering are particularly interesting when evaluating the cost of
a declarative system. They tell us little about desktop market share.

For Moonframe, test two propositions separately. Can an agent build, diagnose
and change a feature cheaply? Can an agent operate the resulting application
reliably with the same permissions as a person? They can share a representation
without sharing access to internal state. The long-term bet is both.

### Ideas to carry forward

| Precedent | Design consequence |
| --- | --- |
| Sketchpad, Garnet, Amulet, InterViews | Direct manipulation, composable layout, inspectable constraints and reactive properties. |
| NLS, Xerox Star | Structured information, collaboration, consistent commands across objects. |
| Smalltalk MVC, Self and Morphic, Lisp machines | Inspect the running object, edit it and resume with state intact. Keep state lifetime independent of placement. |
| NeXTSTEP, AppKit, Qt | Separate actions from controls. Route through focus and the responder chain. Use queued messages across execution contexts. |
| BeOS, Amiga, Erlang/OTP | Independent progress per window, message passing, bounded work and recovery at component boundaries. |
| Delphi, Visual Basic, Interface Builder, Unity UI Toolkit | Working design-time components, palette, inspector, live styling and immediate feedback. |
| HyperCard, Emacs, Tcl/Tk, REBOL/View | End-user extensions and a concise language for ordinary changes. |
| Plan 9, Acme, Oberon | Text, commands and composable interfaces usable outside the GUI. |
| FLTK, Win32, wxWidgets | Small startup cost, long-lived contracts and careful platform integration. |
| Swing, WPF, QML, JavaFX | Themes and replaceable templates, observable properties and bindings. |
| React, Dear ImGui, SwiftUI | Express the current view from state, with few lifecycle rules and direct custom drawing. |
| Elm, Iced, re-frame, SolidJS | Explicit transitions and effects, subscriptions and fine-grained dependency tracking. |
| Android lists, Core Animation | Reuse visible rows, composite independently and animate only changing properties. |
| GPUI, Flutter, Slint | GPU-first execution, stateful reload, control of the rendering pipeline and efficient declarative compilation. |
| Rex | Address running application objects through a discoverable CLI with structured output. |

Reading includes [Morphic](https://bibliography.selflanguage.org/directness.html),
[Self](https://handbook.selflanguage.org/2024.1/morphic.html),
[Haiku](https://www.haiku-os.org/docs/api/), [immediate-mode UI](https://caseymuratori.com/blog_0001),
[QAction](https://doc.qt.io/qt-6/qaction.html), [Elm](https://guide.elm-lang.org/architecture/),
[Vue's dependency debugging hooks](https://vuejs.org/guide/extras/reactivity-in-depth.html#component-debugging-hooks),
[Slint](https://slint.dev/), [GPUI](https://gpui.rs/) and [Rex](https://www.superlogical.com/rex/docs/automate/cli).
The CLI is the relevant evidence here. We did not verify the wording of a talk.

## Architecture and the questions it must answer

Luau, native code and eventually a visual editor produce the same typed
representation. Rust owns platform integration, scheduling, validation and
expensive work. A graph links instances, states, effects, actions, inputs and
source locations. Visual trees are projections for particular windows.
Accessibility, tests, automation and the inspector read projections too.
Preserve native text editing, focus, IME, keyboard and screen reader behavior.
Semantic declarations are a foundation for accessibility, not proof it works.

1. What is on screen? Query roles, labels, selection, hierarchy and bounds.
2. Why does it look this way? Trace a property through rules, state and input.
3. What can I do? Discover available actions, parameters and constraints.
4. What would it do? Show declared effects, or simulate against isolated inputs.
5. What changed? Diff two revisions and follow messages back to their causes.
6. How can I change it? Edit a live property, move a child, extract a component
   or replace a control. Preview the diff and persist an explicit source patch.
7. How can I prove the change? Replay the interaction and check semantics,
   layout, screenshots, accessibility and performance across scenarios.

Keep structural, semantic, interactive, causal, temporal, predictive and
source-editing answers distinct. Mark observed facts, declared intent,
simulation and unknowns. Never infer the reason for a value from correlation.
A disabled Save button needs the failed predicate and validation error. An
Explorer highlight needs the matching class, the selected path and the
message that set it. A 342 px panel needs the parent's available space,
padding, siblings, flex allocation and the maximum that clamped the result.
Only the layout engine can supply the last part reliably.

### What exists

In crates/moonframe-core/src, node.rs and node/snapshot.rs hold typed nodes
and serialize their requested layout, paths and lines. node/instance.rs
distinguishes app-wide mod copies from owner-scoped component instances.
view_access.rs walks mounts and exposes positional references and interactions.
module.rs collects top-level app reads. workspace.rs versions them and
workspace/slot.rs decides when to reuse a view or refresh a list window.
workspace/context.rs and pick_report.rs already gate access to state, props,
messages and read values. The GPUI host exposes moonframe.view tree/act and
render_entry with a PNG and bounds on supported systems. Rune has its own
picker in crates/moonframe-rune/src/inspect.rs. A snapshot alone loses
expression provenance and a positional reference can move after a reorder.

## Seven recommendations in implementation order

1. **Formalize semantics.** Agree on a versioned description of an instance,
   its owner, elements, source, state, props, dependencies, actions, effects,
   diagnostics and children. Assemble rich explanations on demand. Keep
   renderer data small and avoid rebuilding an inspection tree every frame.
2. **Durable identity and typed actions.** Scope logical IDs to instances.
   Use application keys for repeated items. Reject ambiguous or stale targets.
   Declare an action once with title, parameter schema, availability, permission
   and effects. Reuse it in menus, shortcuts, buttons, palette, automation,
   accessibility, tests and macros. Recheck authorization and availability at
   dispatch. An ID is never authority.
3. **Causal inspection.** Start with the exact cache decision and which input
   revisions invalidated the previous reads. Distinguish updates from proven
   state changes, full evaluations from row refreshes and attempts from
   successful draws. Add opt-in bounded timing, message ancestry, read sites,
   unchanged output counts, property origins and layout explanations. Avoid
   recording private values by default. A subscription must not wake idle UI.
4. **Isolate.** Capture relevant source versions, props, plain state, provider
   inputs, dimensions, locale, theme, focus, clock, seeds and recent events.
   Run in a fresh sandbox with effects intercepted. Redact sensitive inputs,
   enforce size limits and identify missing resources. Closures, native handles
   and terminals need explicit adapters. Compare against the live result before
   trusting a replay. Allow checking a small reproduction into tests.
5. **Self-describing CLI.** One protocol for inspector, CLI, RPC and tests.
   Developer mode offers inspect, tree, explain, why, trace, isolate, preview,
   snapshot, diff, profile, replay and validate. Operating mode offers actions,
   invoke, query and subscribe. Use structured errors, JSON schemas and explicit
   targets. Restrict state, source and tracing independently of public actions.
   Keep miniapp boundaries. Production hosts opt in to each exposure.
6. **Push Luau.** Try small typed declarations for actions, keyed collections,
   component state and explicit bindings. Preserve ordinary imperative updates,
   fast sandboxed reload and a short path from a table to a working view.
   Avoid a second state model and mandatory registration boilerplate.
7. **Decide on language evidence.** Keep Luau now. Compare today's Luau,
   declarative Luau and a paper design for a UI language on ten components.
   A Rust DSL offers static checks but harder reload. A new general language
   adds a whole ecosystem. Only pursue a dedicated UI language if precise
   property provenance, safe structural edits, static checks, incremental
   compilation or replay are demonstrably constrained by Luau.

A possible Luau direction is a component with a named save action, an enabled
predicate and a binding to a search field. A button references the action.
An ordinary string value cannot supply a two-way binding. Model a getter and
an explicit update. If language work proves worthwhile, borrow Swift argument
labels, Rust enums and error handling, Elm effects, Zig explicitness, Smalltalk
liveness, QML expressions, HCL structure and Gleam diagnostics. Avoid inheritance,
implicit conversions, user macros, overloading and multiple spellings of one
operation. Lower through a type checker into the same inspectable representation
for interpretation, production compilation, LSP, previews and documentation.

### Measurement contract

Aim for 120 Hz (8.33 ms) and 240 Hz (4.17 ms) where supported, under 100 ms
cold start with 50 ms as the stretch goal for a minimal app, no idle frames,
no browser dependency and no global GC requirement in the native renderer.
Keep Luau collection bounded. Isolate costly work from platform UI threads,
pass messages and immutable snapshots, schedule animation independently,
virtualize large collections and reuse layout, scenes and GPU resources.
Test independent windows by stalling one producer. Measure input to presentation,
p50/p95/p99, allocations, first usable frame and idle work on the same hardware.
Measure inspection off and on separately. Keep GPUI as a reference for Rune
and compare semantic output before expecting identical pixels.

An initial local carry_modifiers_bench run gave 32.4 µs median / 38.2 µs p95
for four panes, 41.2 / 47.8 µs with a modifier dependency, 40.5 / 47.3 µs for
a modifier update. These are core timings, excluding presentation and GPU work.

### The Explorer experiment

Use the actual sidebar and mounted Files tab. Follow a folder expansion through
the files provider, a file selection through the editor and a style through
tree-selected. Keep same-named files in separate directories distinct and
scope them to the current project. Test reorder, multiple instances, collapse,
missing and ignored files, keyboard focus, loading and empty states, scrolling
and provider failures. Budget directory enumeration separately from view
construction. A virtual list is little help if every selection walks the project.

1. Understand the running tree, actions, dependencies and invalidations.
2. Operate the same controls through semantic identity and observe selection.
3. Reproduce a failure independently, change width, appearance and locale,
   replay the sequence and compare before and after.
4. Modify the real component. One benchmark task is to add optional file sizes,
   hide them below 240 px and preserve keyboard behavior and scrolling speed.
   Measure against the component's allocated width, not the whole window.

Repeat with a conversation list, command palette, tab strip, settings form,
data table, search field, dialog, tree view and document editor. Hold tasks,
inputs, tools, budgets and acceptance tests constant across agents. Record
source and edit tokens, iterations, first-pass correctness, static diagnostics,
self-correction cost, reload time, allocations, dependency precision, inspection
coverage, human readability and end-to-end time. A sketch cannot provide runtime
measurements. Report missing evidence explicitly.

## First working experiment (historical Bash baseline)

The native experiment below supersedes this provider and the original CLI.
Built against 87ddec0f. Use the built-in Explorer or add a Files tab from
the tab menu. Both run the same Luau on Rune and GPUI. No new language,
package, desktop service or filesystem mutation is needed to browse.

- Open folders with a click. The sidebar opens Markdown in one click. In a
  Files tab a click selects, a double click opens Markdown, and sizes appear
  when available. Other file types can be selected. These are provisional
  interaction choices. The editor currently accepts md, markdown and mdx.
- Type part of a name to filter the expanded tree. Up and Down change the
  highlighted row with the input focused. Enter acts on it and Escape clears
  the filter. Results show relative paths to disambiguate repeated names.
  The filter performs a literal match after Luau lowercasing. It does not
  walk closed folders or implement Unicode-aware Finder search.
- Explorer indexes contiguous ranges of provider entries, splitting them at
  open directories. It resolves paths for the rows it needs. A nonempty
  filter still scans the expanded entries. The selected path includes the
  project root. The temporary keyboard cursor is an index and can move to a
  different entry on a concurrent reorder.
- The provider batches stat calls and removes a subshell per entry. An
  incomplete stat batch loses its size labels to avoid assigning sizes to
  the wrong names. A partial listing is flagged at the 500 entries per
  folder, 100 expanded folders or aggregate value limit. It still enumerates
  the whole folder before sorting, polls for changes and publishes a whole
  snapshot. The independent 1 MiB transport limit still applies.
- GPUI and Rune now use one calculation to reveal a requested list row.
  Rune waits for a viewport, jumps once and fills the destination. A new
  sequence can request the same destination again. Test this separately
  from input focus and filter semantics.

### What the seven recommendations delivered so far

1. **Representation.** Optional semantic metadata travels through the Luau
   declarations, Rust node reader, bounded snapshots, core view tree and
   GPUI provider response. Version 1 is the Explorer experiment's format.
2. **Identity.** Named clicks resolve against the current tree by owner,
   action and logical ID. They survive a reorder and reject ambiguity,
   lost access, disabled controls and missing targets. Explorer uses a
   root-qualified path, so a rename changes identity. Replacing a file at
   the same path reuses it. Unnamed references remain positional.
3. **Causes.** ViewCause records the first reason the cached result could
   not be reused, including the key and revision for a changed app read.
   Cache hits preserve the last reason. A row refresh is distinct from
   reevaluating the view. Delivery to update alone proves no state change.
4. **Isolation.** A temporary shell mounts the real Explorer and editor.
   Capture runs the Bash files provider for the chosen folder. Replay feeds
   saved listings through the production JSON converter and checks requests,
   the tree, selection and the editor's tab request at each step. Replay uses
   the current checkout and works after removing the original folder.
5. **CLI.** Run the following from the checkout on a system with Bash.
   Keep recordings private. They contain absolute paths, names, sizes and
   ignore flags. The CLI does not read file bodies or launch an editor window.

   ```sh
   just explorer
   just explorer inspect app expand mods
   recording=$(mktemp)
   just explorer isolate . expand app open README.md > "$recording"
   just explorer trace "$recording"
   just explorer replay "$recording"
   ```

   A trace from this checkout showed expand requesting the app folder.
   The next view reported a change to the files input at revision 12.
   Opening README.md then changed selection from empty to README.md and
   requested component:markdown-editor with that path and project root.
   Trace verifies replay before reporting transitions. Revisions are local
   to a run. A tab request proves intent, not successful file loading.
6. **Declarative Luau.** The author attaches a name directly to the control.
   Reuse the ordinary click dispatch and permission checks. Do not put
   private message fields in the public metadata.

   ```luau
   ui.row {
       semantic = { id = path, action = "explorer.select" },
       selected = path == selected,
       msg = { select = path, root = root },
       ui.text { name, truncate = true },
   }
   ```

7. **Language decision.** Keep Luau. This experiment needed renderer support
   for scrolling, a provider budget and a way to name a click. None requires
   different syntax. The unanswered questions are how to make bindings,
   property explanations and source edits reliable without excessive author
   annotation. Run the ten-component comparison before revisiting syntax.

### Local measurements

Back-to-back runs on the same Mac. The provider test alternated the old
and new Bash scripts nine times against 500 real files in a temporary folder.
Median process start through JSON output fell from **463.17 to 52.57 ms**
including sizes. This measures one directory outside Git. Finder, filesystem
watcher latency, GPU work and time to first interactive frame were not timed.

Release build of explorer_bench, old and new Luau on the same current core.
Each case took 100 samples after 10 warmups. The synthetic sidebar input
includes file sizes. A 2,000-entry flat folder is a stress case beyond what
the current provider will send. Times are median / p95 in milliseconds.

| Work | Before | After |
| --- | ---: | ---: |
| 500 rows, view evaluation | 1.076 / 1.250 | 1.236 / 1.282 |
| 500 rows, scroll | 0.009 / 0.090 | 0.009 / 0.090 |
| 2,000 rows, view evaluation | 1.641 / 2.999 | 1.227 / 1.249 |
| 2,000 rows, scroll | 0.419 / 0.481 | 0.612 / 0.653 |

The scroll test advances 32 rows through 64-row windows. The small case
benefits heavily from retained rows. Large views got cheaper to reevaluate
but fresh rows got more expensive. In a separate run, eagerly cloning the
array reduced the 2,000-row scroll median from 612 to 507 µs while raising
evaluation from 1.21 to 1.82 ms. Removing semantic metadata alone gave
579 µs. Keep lazy access for now and profile batched row reads next. Avoid
a second permanent copy of the tree. No claims of Finder parity follow.

The independent four-pane benchmark compared old and new optimized Rust
builds. Plain carry p50 went from 31.5 to 31.1 µs, modifier-dependent views
from 40.8 to 40.3 µs, and modifier changes from 39.4 to 39.5 µs. Treat
differences this small as inconclusive.

```sh
uv --no-config run --no-project python -B scripts/explorer-bench.py
cargo run --locked --release -p moonframe-core --example explorer_bench
cargo bench --locked -p moonframe-core --bench carry_modifiers_bench
```

The Python benchmark accepts one or more provider script paths. The Rust
example accepts an optional app directory containing the mod and icon component.

### Evidence and next decisions

The focused tests cover reference stability, disabled and ambiguous actions,
permission checks, syntax errors, project changes, repeated names, cache
decisions, folder limits, deleted input directories and divergence. GPUI
dispatches the named control after a layout change. Rune tests actual hit
testing, single and double click, typing, Down, Enter, Escape and scrolling
to row 500 and back.
Both hosts rendered the real Explorer and Files tab side by side in an isolated
shell. GPUI still needs a direct double-click test. Accessibility and
end-to-end presentation latency still need checks on both hosts.

The priority after this first pass was **a responsive large directory**. Build a read-only
paged provider with cancellation, stable ordering and updates that preserve
scroll position and selection. Use a 10,000-file folder and measure first
usable rows, rapid navigation, a rename during selection, scroll p99, filter
latency and idle work against Finder. Preserve the shell provider as a baseline
until the replacement earns its complexity. Then expose allocated container
width to Luau so the size column can disappear below 240 points on either host.

For the runtime, add a bounded, opt-in history linking inputs, messages,
updates, row work and draws. Make a recording from a live instance with
source identity, captured inputs and an explicit redaction policy. The current
CLI has no live attachment and acts only on drawn sidebar controls. Extend it
to offscreen targets, typed parameters, effect declarations and live previews
once a second component verifies the API. A property-level explanation or
automatic source rewrite still needs separate evidence.

## Native collections and live inspection

**Decision.** Keep Luau as the authoring language. Spend the next engineering
cycle on the cost and observability of an interaction across the runtime.
The value of Explorer is that it forces a real application to combine slow
inputs, keyboard interaction, a changing collection, a mounted instance and
two rendering engines. A Finder feature belongs in this experiment when it
exposes a missing capability in Moonframe.

### What shipped in the worktree

- The read-only native provider in `moonframe-docs/src/explorer.rs` shares
  project selection and path checks with the editor. Both hosts register
  it as files. The editor registration still has its own feature switch.
  The Bash implementation remains available as a benchmark baseline.
  The native provider reuses the workspace's notify dependency.
- `moonframe-providers::latest::Latest` runs one job on a dedicated worker
  with one replaceable pending input. A revision changes when a request
  arrives. Indexing and search check it between entries. Superseded results
  are checked again before delivery. Watch callbacks have weak handles.
  Dropping the job cancels it. A blocked OS call, sort or Git subprocess can
  still delay the next answer. Use this for replaceable queries only.
  A save operation or chat send must keep its own delivery guarantees.
- The worker sorts folders first, then lowercase names and original spelling.
  It supplies immutable virtual lists, one-based positions of expanded
  folders and per-owner search hits pointing into those lists. Only requested
  rows cross into Luau. A Files tab requests sizes. The sidebar alone skips
  that metadata work. Search uses a literal Unicode-lowercased substring over
  the owner's expanded tree. There is no fuzzy matching or normalization.
  The fallback for plain Luau tables still runs in the view.
- The root and up to 100 expanded folders are watched nonrecursively.
  Failure to install a watch enables a three-second fallback refresh.
  An event can cause a rescan of all watched directories. Unchanged folders
  and search projections retain their identity to avoid a redundant publish.
  The worker still enumerates and sorts a full directory before the first
  rows appear. Memory grows with its contents. The current newline protocol
  skips names containing a newline and names that cannot be decoded as UTF-8.
  Git metadata directories, .DS_Store and traversal outside the root are
  excluded. A closing tab needs an explicit owner-release protocol before
  we rely on this model for many short-lived instances.
- During measurement a windowless Rune instance alternated the workspace
  system appearance with the main window. Idle process samples were around
  7–14% CPU. Making the main window the source of the shared value stopped
  the loop. Subsequent idle samples read 0.0%. A regression test failed
  before the fix and passed after it. This is a sample of CPU usage, not
  a power measurement or a guarantee of zero wakeups.

See [Rust directory enumeration](https://doc.rust-lang.org/std/fs/fn.read_dir.html)
for ordering and entry errors and [notify](https://docs.rs/notify/latest/notify/)
for watcher behavior and platform limitations.

### What changed for the seven recommendations

1. **Semantics.** The same public target now describes Explorer rows and
   the tab style and title bar choices of the Layout picker. The two mods
   have different state and effects. A test drives the real picker and
   verifies selection and the published looks topic. Still missing are
   property origins, bounds and a common description of effects.
2. **Identity and actions.** An owner plus `SemanticAction { action, id }`
   can produce a reference directly. Both discovery and invocation use
   the same encoding. The view must still contain a unique, accessible,
   enabled control. The next step is a typed declaration for parameters,
   availability and effects. Test rename and reorder with a stable logical
   selection and viewport anchor before standardizing keyed lists.
3. **Causes.** `Workspace::trace_view(owner, true)` starts a per-instance
   buffer. `Slot::view_history()` yields the last 128 updates, draws and
   changed row refreshes, their duration, outcome and draw cause. Passing
   false frees it. No state values or message bodies are stored. Disabled
   tracing takes no extra clock readings. This covers core execution.
   Correlating provider work, frame scheduling and presentation needs
   an interaction ID propagated across those boundaries.
4. **Isolation.** Capture now feeds the actual Luau request to the native
   worker and records that request and its answer. Replay reconstructs
   virtual lists row by row without running a provider. It checks the
   request, semantic tree, selection, cause and editor intent. A test
   selects row 10,000 and verifies replay after deleting the fixture.
   Captures include private paths and names. They are local, unredacted
   and potentially large. A live recorder needs redaction, byte budgets
   and source identity before it is safe for general sharing.
5. **CLI.** `just explorer` prints the current protocol. The earlier
   inspect/isolate/trace/replay examples still work. `reveal N` requests
   a window beginning at a one-based row and rejects out-of-bounds rows.
   `profile` reports the observed execution separately from deterministic
   replay. The command targets a fresh sidebar workspace. A live app still
   needs an explicitly authorized way to connect.
6. **Luau.** No separate command registry was needed for the picker.
   An existing row with `msg = { layout = layout.id }` also declares
   `semantic = { action = "looks.layout", id = layout.id }`. A second
   view confirmed that action identity and profiling are reusable.
   Try a third, high-churn component such as a conversation list before
   promoting the Explorer's collection logic to a general binding API.
7. **Language.** Two real components give us examples of concise Luau
   declarations. We have no evidence that a new language would solve
   the measured renderer delay. Continue the ten-component study. Keep
   a record of actual limitations in diagnostics, safety and live edits.

A local `just explorer profile app expand mods reveal 8` reported a 23 µs
update, a 617 µs draw following that message, a 1,685 µs draw after the files
revision changed and a 32 µs row refresh. This single debug example explains
the sequence. The durations exclude waiting on the worker and presentation.
With tracing off, a separate optimized four-pane benchmark comparing the
old and current binaries back to back measured 31.8 → 31.5 µs for a plain
view, 40.7 → 41.2 µs for modifier-dependent views and 40.9 → 40.4 µs
for modifier changes (medians of 1,000). No clear regression or gain there.

### Finder comparison, December 14, 2026

**Question.** When a person clicks the disclosure triangle of a closed
folder containing 10,000 files, how long until child names are visible?

All three used the same physical directory with 10,000 empty files named
sample-00000.txt through sample-09999.txt outside Git. The Apple silicon
macOS 27.2 VM had four vCPUs, 8 GB and a 2560 × 1440 display at 2× scale.
Each series began with the app already open. Discard sample zero, keep
the next ten, and repeat. Times are milliseconds. The pooled median uses
all 20 observations per app.

| App | Series 1 | Series 2 | Pooled | Min to max |
| --- | ---: | ---: | ---: | ---: |
| Finder list | 96.3 | 71.9 | 79.8 | 55.8 to 212.0 |
| GPUI | 85.5 | 76.2 | 79.2 | 55.5 to 125.1 |
| Rune | 116.3 | 116.5 | 116.4 | 114.4 to 182.6 |

The probe posts a press and release, then uses the presentation timestamp
of the first complete [ScreenCaptureKit frame](https://developer.apple.com/documentation/screencapturekit/capturing-screen-content-in-macos)
where more than 3% of the pixels in a 110 × 90 point child-name region
differ from the closed background by more than 80 green levels. It excludes
the cursor and disclosure row. The area must clear below 0.3% on collapse.
The probe waits 750 ms between observed transitions and the next click.
This is a pixel-change proxy for visible text. It does not test when every
file becomes interactive. The first Finder trial was 207.7 ms, followed by
63.1 and 66.1 ms. That is insufficient evidence for a cold-cache result.

The Moonframe runs used the real mod in a minimal shell with no user layer
or bundled icon assets, in optimized development builds. Finder displayed
additional metadata and icons. Runs were sequential and the VM was shared
with other host activity. The builds preceded the opt-in timing hooks,
unchanged-filter reuse and the Layout picker annotations. The 0.6 ms gap
between GPUI and Finder is smaller than run-to-run variation. The data
supports comparable warm expansion time for this case. Rune took about
37 ms longer. These numbers say nothing about native hardware at 120 Hz,
startup, scrolling, energy, cold disks, large repositories or feature parity.

In earlier optimized series with eager size lookups, Rune took 149.1 ms
and GPUI 74.4 ms. After narrowing metadata and indexing open positions,
Rune improved consistently. GPUI showed no reliable benefit. Separately,
the idle fix stopped unnecessary CPU use without a clear latency benefit.
Do not attribute the full difference to any single optimization.

[Reproduction steps](../scripts/explorer/README.md) and
[raw samples in milliseconds](../scripts/explorer/expansion-ms.csv) are
kept with the [probe](../scripts/explorer/visible.swift).

### Next decision

Instrument the same interaction from input through provider receipt,
queueing, scan, publication, Luau, layout and presentation on each host.
The current data cannot locate Rune's extra time. Compare release builds
on real hardware and repeat on a large Git repository. Then measure filter
latency during rapid typing, scroll p99, selection under rename and idle
work. Make the instrumentation useful on a conversation list too. Defer
copy, move, trash, previews and Finder-specific polish while that work is open.

### Follow-up, measuring the interaction

The [interaction postmortem](interaction-postmortem.md) picks up the
experiment above, including two Moonframe fixes, the GPUI proposal and
the third Luau component. The [measurement tables](interaction-measurements.md)
are generated from the [individual samples](../scripts/explorer/raw/).

[Competing input and replay](revision-replay.md) extends the experiment
through the accepted provider revision and the resulting list window.
It captures a repeatable freshness failure and compares two ways to open
a fresh workspace for the same recorded actions.

[Shared view conversion](view-cost.md) follows the same controls through
a paired inbox update and a real Explorer selection. It separates row
callbacks from validation, documents the improvements in both hosts'
shared runtime and proposes a correctness test for bounded reuse.

[What a reused row still costs](reader-cost.md) tests that proposal.
It counts Rust allocations, compares fresh and frozen Luau rows under a
prepend and checks both native hosts against a separate display clock.
The [physical display study](physical-display.md) records the limits of
the timing evidence.

[When a checked row can cross a redraw](checked-rows.md) follows the
same Luau row through native validation and a second draw. It tests
six update patterns, measures the memory left when an inbox empties
and records when building fresh rows is cheaper.

[Transferring checked rows](row-transfer.md) tests whether a successful
draw can take ownership of old row allocations safely and repeats the
experiment on Commonplace's notes library. [Incremental frame work](frame-work.md)
compares a single changed inbox with a forced redraw and a clean or
stale step on each renderer.

[Native work per pane](native-panes.md) measures the unchanged sibling,
follows Rune through its idle decision, and demonstrates a first-frame
resize failure in a GPUI optimization experiment. The [invalidation
tests](incremental-validity.md) cover offscreen edits, scrolling and
style changes in two real applications.

[Current viewport experiments](current-bounds.md) separate the buffered
Luau window from native construction. They compare first-frame input,
layout retries and intermediate animation colors on GPUI and Rune.

[Motion and continuous scroll](motion-and-scroll.md) tests the same
logical item across reorder and buffer changes, measures the GPUI draw
budget and recovers missed edge clicks in Rune.

### From benchmarking to live changes

[Live development](live-development.md) connects the next three experiments.
An operating client discovers one mounted control, a developer asks what
the runtime observed, and a disposable workspace tries a real Luau change
before reloading and undoing it. The record separates simulated layout
inputs from measurements taken by GPUI and Rune.

### Checking the original goal against the implementation

The [seven-question review](framework-progress.md#seven-questions-for-a-running-app)
checks user outcomes separately from the implementation recommendations.
The [Save experiment](framework-progress.md#one-session-across-the-three-tracks)
connects inspection, reversible edits and native keyboard input on both
hosts. The [review and reload studies](framework-progress.md#review-write-and-observe)
follow a proposal through review and a separate editor write through
the filesystem watcher. The [temporary commit](patch-commit.md) now
guards the approved source through publication. [Incremental reload](incremental-reload.md)
covers isolated shell edits, and [guest observations](first-pixel.md)
separate first response from animation. [Individual mod reload](module-watch-native.md)
now works in opted-in test hosts. The [palette](framework-progress.md#one-session-from-a-click-through-undo)
and [Explorer](vision.md) demonstrate reviewed edits and undo. [Relay](relay-integrated.md)
adds a private layout offer and an inert view of the candidate on both
hosts. A [point hit](visible-integrated.md) now selects the editable
row. [Studio](visible-studio.md) uses checked output for the preview.
The [native test](visible-native.md) distinguishes the focused state
of a field from what macOS reports as focused.
[Live Studio](unified-integrated.md) now joins point selection, explanation, review and undo in both renderers.
The [next milestone](framework-progress.md#next-milestone) puts
a person in that review loop.
