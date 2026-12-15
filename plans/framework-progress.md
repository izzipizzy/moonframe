# How far can an agent get with Moonframe?

15 December 2026. This review covers the work in [PR 440](https://github.com/moonframehq/moonframe/pull/440).
The [desktop discussion](https://chatgpt.com/share/6b1f9fe1-15c8-83e8-b1d2-3ec56a06a2d2)
started with the speed and qualities developers valued in earlier frameworks.
The [follow-up](https://chatgpt.com/s/cx_6b1fa48ceffc819182fdf232d2b162f2)
asked whether a person could use an agent to inspect and modify a running
application. The [plan](semantic-runtime.md#seven-recommendations-in-implementation-order)
kept Luau and both renderers. Explorer provides a repeatable workload.

**The experiment works in two controlled applications.** The operating and
developer APIs can cooperate in one process. The operator can pick a real
control and follow the result. A developer can inspect selected facts, test
an edit in isolation, reload and undo it. Today the developer still writes
the capture, the edit site and the pass criteria for each application.

## Try it

- Run `just actions --inspect --operate`. Send one JSON object per line.
  Start with `{"method":"describe"}`. The process opens an isolated app
  with real Explorer, editor and layout modules over a synthetic directory.
  Omit either grant to exercise the permission boundary.
- Run `just live-edit` for the [two reversible edits](../scripts/explorer/raw/live/two-components.json).
  Both run in temporary workspaces. Neither changes a user's files.
- Run `just authoring` for paired timings, or `just authoring named` and
  `just authoring explicit` to read the two programs.

In a single [session](live-actions.md), query `explorer.open` on
`/sample/readme.md` with owner `explorer`. Use its revision to subscribe,
explain and invoke. Use the change notification's new revision to explain
again. [Recorded output](../scripts/explorer/raw/live/inspection.json)
shows selection turning on, the addition of the `tree-selected` class and
a successful draw after message delivery. Reusing the first revision failed.
This records the owner's work. It cannot prove which statement caused the
highlight. Invoking open here requests a tab and runs no external editor.

## Seven recommendations revisited

1. **Semantic representation.** The shared tree covers roles, accessible
   names, actions and virtual-list coverage. Owner and instance IDs distinguish
   controls with the same ID. The public catalog omits the raw click payload.
   A versioned graph joining layout, state, effects and source across native
   hosts remains open.
2. **Identity and actions.** [Scoped dispatch](live-actions.md) checks the
   host grant, owner, target, availability and current draw. A remount expires
   its subscription. An unchanged draw can invalidate a token without
   notifying. Query again before invoking. Only built local clicks are
   supported. Shared typed parameters, validated effect descriptions, menu
   and shortcut integration remain open.
3. **Causal inspection.** [Explain](live-explain.md) distinguishes observations,
   declarations and unknowns. It handles reads, traces, errors and missing or
   ambiguous rows. The conversation row has no source line. We need provenance
   through reused components, the selected predicate, winning style and measured
   allocation. A draw also needs a separate presentation signal.
4. **Isolation.** [Explorer](live-development.md) and [two inboxes](live-conversation.md)
   now share a driver. It compares a fresh baseline to live state, previews,
   checks the source before replacement and attempts undo even after a bad
   live draw. The draft text disappears while each inbox keeps its selection.
   General capture still needs opt-in data adapters, clock and seed handling,
   source versions, effect policy and safe recovery from concurrent edits.
5. **Self-describing CLI.** The persistent example now supports discovery,
   query, watch, unwatch, dispatch and redacted explanation. Watches are
   host-driven and bounded. There is no listener, background polling or
   arbitrary code execution. GPUI's provider adapter has discovery and
   invocation. Attaching the same approved protocol to a chosen running
   window on both hosts remains open.
6. **Push Luau.** The new opt-in helper below connects one semantic target
   to its local update message. It shortens ten small examples. It does
   not cover external effects, bindings or general component authoring.
7. **Language decision.** Stay with Luau. The experiment below measures
   controls, not ten full applications or independent agents. Complete the
   [matched task study](semantic-runtime.md#the-explorer-experiment) before
   considering a new syntax. Preserve first attempts, diagnostics, corrections,
   edit and context tokens, allocations, time and human review. A paper
   language design cannot supply runtime evidence.

## Measuring the Luau helper

```luau
ui.action("document.save", "draft", ui.button { label = "Save" })
```

The [prelude](../crates/moonframe-core/src/prelude.luau) clones the plain
control so a memoized element remains reusable. It attaches a frozen
`{action, id}` as both public target and local message. The host still
validates the declaration. Keep private data out of IDs. Use the explicit
form when the message needs different fields or a destination. A conflicting
click or unsupported element is rejected at runtime. Luau's `Element` type
does not distinguish a button from a text node.

The [release experiment](../crates/moonframe-docs/examples/authoring.rs)
generates ten controls representing the ten planned tasks. Each explicit
control declares the target once and references it as `msg` and `semantic`.
The first paired test passed. It compared the public trees, including names,
then checked every delivered message, explanation availability and absence
of external effects. Both programs passed strict Luau analysis. A numeric
ID initially passed in a scratch folder without the app's strict settings.
With `--!strict`, the checker reported the expected string versus number
error. Use strict mode when reproducing outside the app.

One Apple M4 Max, release builds, three warmup pairs, then 50 alternating
pairs. Each invocation total sums ten timed calls including target validation,
dispatch and view updates. Initial discovery, checking effects and explaining
are outside the timer. Reload includes reading the tiny temporary workspace,
with warm caches. Values below are nearest-rank p50 / p95 in microseconds.

| Program | Bytes | Reload | Ten invocations |
| --- | ---: | ---: | ---: |
| [Earlier runtime, explicit](../scripts/explorer/raw/authoring/before.json) | 1,716 | 184 / 338 | 432 / 496 |
| [Current runtime, explicit](../scripts/explorer/raw/authoring/after.json) | 1,716 | 178 / 376 | 425 / 481 |
| Current runtime, helper | 1,216 | 179 / 309 | 473 / 536 |

The earlier runtime was a temporary archive of `18b130c5` with the same
harness and `source(false)` for both arms. Only the explicit arm is shown.
The builds ran back to back. In the current build the helper saved 500
source bytes (29%) and cost 48 microseconds more per ten invocations (11%).
This is a convenience for authors. Keep fast list paths explicit until
measured. An [initial trial](../scripts/explorer/raw/authoring/proxy-clone.json)
used the proxy-aware clone on ordinary controls. A
[second trial](../scripts/explorer/raw/authoring/direct-clone.json) kept
the native clone private to the prelude after checking for an ordinary
table. The paired median gap fell from 71 to 47 microseconds. These are
small samples and do not establish an application-wide speed difference.

## Performance and next decision

Earlier [view work](view-cost.md) cut paired full-update medians from
6.478 to 4.190 ms. The original 96% included conversion as well as Luau.
[Scroll work](rune-scroll.md) removed eight missed edge clicks in a specific
28-click trace, at a cost. The [Finder comparison](semantic-runtime.md#finder-comparison-december-14-2026)
measured warm folder expansion in a VM. It did not demonstrate general
parity. The [upstream experiments](../scripts/explorer/upstream/README.md)
remain proposals.

In the [new width study](live-width-next.md), wrapping nearly halved
the time for two forced debug frames, but Rune did not consistently
hide the label and both inspection trees kept the clipped text. Keep
the existing behavior until layout and inspection agree. The first
draw on a threshold crossing can still use the preceding width.

**Next acceptance test.** Pick a conversation in an already running
window. Grant read-only inspection and export a redacted capture. Verify
the same target, geometry and visible content on both hosts before editing.
Reject changed source, a stale action, a denied effect and an incompatible
state migration. Then make and undo a change with the original selection
and keyboard focus intact. Measure physical input to presentation and idle
wakeups separately. This would remove the largest remaining dependence
on hand-written fixtures.
