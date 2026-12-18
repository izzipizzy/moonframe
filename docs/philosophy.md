# Moonframe Philosophy & Architecture

**Moonframe is a native application framework for building software that people
and agents can understand, operate and change while it runs.**

Imagine you're halfway through reviewing a folder of files. You want to see
file sizes in a narrower sidebar. You point at a row and ask, “Why did the
size disappear?” You try a different layout, open a few more folders and
decide you liked the old layout better. You put it back.

Which folders should be open now? The ones you just opened.

That small expectation is a demanding test of an application framework. It
has to distinguish the file from the row that draws it, the rule that hid
the size from the data it used, and a change to the program from the work
you did with it. **Undo the edit, not the work.**

That's what we mean by *malleable software*.

> **Where v2 stands.** The [Explorer journey](../plans/vision.md) now runs
> on both GPUI and Rune. Each native test picks a real row, explains its
> missing size, previews an authorized width change and undoes it after
> opening two folders. Both folders and the new selection survive.
> The host scripts the approvals in a disposable project. Each application
> decides which actions and edits to expose.

## Why build a framework?

Smalltalk let a programmer inspect a running object, change it and carry on.
HyperCard gave people a way to build tools for their own work. In Emacs, the
editor you use is also the place where you can change the editor.

We want that closeness between using software and making it, with the
keyboard behavior, text input, scrolling and responsiveness people expect
from a good native application.

An agent makes it possible to describe a change without knowing the language
the application was written in. But give it a screenshot and a source tree
and it still has to guess which loop produced a row, which copy of the
sidebar you meant, and how to get back to the state where the problem
occurred. A developer debugging the same problem needs those answers too.

The framework is in a position to know. It mounts the component, delivers
its messages, reads its inputs and checks the view before handing it to a
renderer. If it preserves the right connections, an inspector, a test and
an agent can all start from the running application. Each app author
shouldn't have to build that machinery again.

This is the step from live reload to v2. **Live reload shortens the trip
from source to screen. We also want a reliable way back.**

## Six primitives

Here's the vocabulary we use to reason about an application. You can see
all six in [Explorer](../app/mods/explorer/main.luau), the file browser in
the starter app.

| Primitive | What it means | In Explorer |
| --- | --- | --- |
| **Component** | A reusable part of the interface. A stateful component can have several independent instances. | A file browser mounted in a Files tab. |
| **State** | What an instance remembers between updates. | The selected path and the folders you've expanded. |
| **View** | A description of the interface for the current state and inputs. | Rows, indentation, labels and selection styles. |
| **Action** | A named operation offered on a particular target. | Select `/sample/main.rs` in this browser. |
| **Message** | A value delivered to an update function. | The selected path and its root. |
| **Provider** | A source of data or a service the application can ask to do work. | The files provider publishes directory entries and changes. |

These are concepts, not six objects you have to register. In the Luau API,
the **shell** lays out the window. A **mod** is an application unit with its
own `init`, `update` and `view`. Mods compose reusable components with `use`.
A simple component can return a view directly. A stateful one gets an
instance of its own. We call the instance responsible for a particular
piece of state and its view the **owner**.

### Follow one click

In a framed Files tab, the row for a file declares both what a person can
do and the message the application handles. Here's the relevant part of
[the row definition](../app/mods/explorer/main.luau), simplified to the
file-selection case:

```luau
return ui.row {
    selected = selected,
    accessibility_label = at.path,
    semantic = { action = "explorer.select", id = root .. "/" .. at.path },
    msg = { select = at.path, root = root },
    -- The row's icon, name and other children go here.
}
```

1. A person clicks the row. Alternatively, an authorized client discovers
   `explorer.select` on that file in that instance and invokes it.
2. Either way, the row supplies its own message. The client doesn't write
   `state.selected` or invent a message to send elsewhere.
3. `update` records the selection. `view` reads the state and `app.files`
   to describe the rows. The selected row receives the `tree-selected` class.
4. Rust checks the returned elements. The native host lays them out and draws
   the result. An observer can now check which file is selected.

Why distinguish an action from a message? The public operation is *select
this file*. How the app represents that selection is its own business. A
keyboard shortcut, a menu and an agent should be able to refer to the same
operation even as the implementation changes. Today's experimental action
interface covers a narrower case: supported local clicks on built controls.

## One application, several ways to understand it

```mermaid
flowchart TB
    app[Luau shell, mods and components] -->|view and requests| core
    core[Shared Rust runtime] -->|messages and inputs| app
    core -->|requests| services[Providers]
    services -->|results and changes| core
    core -->|checked view| host[Native host: GPUI or Rune]
    host -->|input and layout observations| core
    core -->|permitted observations| tools[Inspector, tests and agents]
    tools -->|authorized actions| core
```

The diagram shows boundaries of responsibility. It doesn't require a second
copy of the application running alongside the first.

**Luau describes the application.** The shell, layout, controls, styles and
ordinary interaction logic can live in editable files. `init` can take prior
state on reload. The author decides how to carry it forward when the shape
of the state changes. Saving a Luau file doesn't require rebuilding Rust.

**Rust owns the runtime.** It manages instances, routes messages, tracks
inputs, checks the Luau view against the element types it understands and
coordinates work with the host. A checked view is useful before anyone draws
it. For example, a test can check a selection without comparing screenshots.

**Providers connect the app to the world.** Reading a directory, querying a
database or talking to a server shouldn't hold up a frame. A provider can
publish results for views to read and accept requests from updates. An app
can use a separate process or supply its own [native Rust
provider](library.md#native-providers). The backend stays yours.

**The native host knows what actually happened on screen.** GPUI is the
default desktop renderer. [Rune is experimental](rune-coverage.md). They
share Luau application code and the checked view model. The host still has
to handle layout, drawing, focus, text input and platform integration. A
label in a checked tree can be clipped in the window. A semantic label alone
doesn't establish that a screen reader can use it. Those claims need tests
at the native boundary.

**The application decides what to expose.** You can start with the supplied
app, run a different app as a profile, or [embed Moonframe in your own Rust
executable](library.md). You can ship a product with its own identity,
backend and release process. It needn't offer a live editing session.

## Why these choices?

| Choice | What it buys us | What it costs or rules out |
| --- | --- | --- |
| **Luau for the editable layer** | A small embeddable language with optional types, ordinary functions and fast reload. | Arbitrary code can compute a property. Knowing the source line doesn't automatically explain the result. |
| **Rust for the runtime and native work** | Control over scheduling, memory, integration and expensive operations. | Values crossing from Luau need checking. Building and converting large trees can consume a frame budget. |
| **Declarative views and explicit updates** | We can examine what a component asked for and exercise an update independently of drawing. | State must live somewhere deliberate. Replacing a view can't recover work hidden in a discarded closure. |
| **Identity independent of position** | A selection can follow a file when another row appears above it. Two tabs can show the same file independently. | The app must supply good keys. If two targets are indistinguishable, automation must refuse to guess. |
| **A shared model across renderers** | A second implementation reveals where assumptions about one toolkit leaked into the application API. | Each host needs its own integration, measurements and conformance tests. Coverage differs. |
| **On-demand inspection** | Developers can ask detailed questions without requiring a full diagnostic history on every frame. | Some questions need tracing enabled in advance. Missing evidence must stay unknown. |

Why not invent a UI language? We want to see how far ordinary Luau plus a
few explicit declarations can take us. If we can't reliably trace a property,
check an edit or avoid unnecessary work, that's evidence for changing the
model. A new language would also mean a new ecosystem for every app author.

## Operating an app and changing it are different permissions

“Select this file” and “change the way selected files look” might come from
the same person in the same conversation. They warrant different access.

| | Operate | Develop |
| --- | --- | --- |
| **Question** | What can I do here? | How does this work, and can I change it? |
| **Information** | Permitted controls, targets, selection and availability. | Separately authorized diagnostics, inputs, state or source. |
| **Example** | Invoke the file row's existing action. | Preview a change to the row's spacing. |
| **Check** | Did the intended file become selected? | Did spacing change without disturbing selection? |

The distinction applies to people, agents and test tools alike. A client
that can select a file doesn't thereby get to read private state, run Luau
or edit the application. Even discovery and invocation can be granted
separately.

The [experimental action API](../plans/live-actions.md) checks three things:
**which instance**, **which target**, and **which revision**. If the view
changed since discovery, the client must look again. A revision establishes
freshness, never permission. The host grants access and the runtime checks
it again when the client acts. The app remains responsible for authorizing
any downstream operation, such as writing a file.

### What it means to undo a live edit

Ordinary source reload and a reviewed in-memory preview serve different
purposes. In the [v2 edit experiments](../plans/window-edits.md), a trusted
host supplies the original source and a reviewed replacement. A client can
request a preview within that grant. It can't send arbitrary code or choose
a file to overwrite.

The runtime reproduces the current view from captured inputs and tries the
replacement in a separate Luau VM. It checks that the differences fit the
allowed change. If the live revision is still current, an authorized client
can apply the preview. No source file is written.

Now return to the folders you opened after trying the new layout. Restoring
the old VM would also restore its old selection and expansion state. Strict
undo refuses. The [recovery experiment](../plans/window-recovery.md) instead
tries the old source against the **latest** compatible state and inputs. That
requires another preview and approval. If the application has changed in a
way the runtime can't reconcile, it stops.

This verifies a particular view, not every future event handler or unseen
row. Only serializable data crosses into the fresh VM. Reviewing the source,
persisting a change and reversing external effects are separate problems.
Undoing a layout change cannot unsend an email.

## Seven questions for a running application

These are our acceptance criteria for v2. The middle column describes
specific evidence in the framework or its experiments, not a universal API.

| Question | What we can demonstrate | What we still want |
| --- | --- | --- |
| **What am I looking at?** | Inspect a built control, its owner, label and selection. | Connect that description to the exact visible, unclipped result in a presented frame. |
| **Why does it look this way?** | Report the evaluated width rule on a picked row, declared classes and what triggered a view update. | Explain the predicate, winning style and layout constraints that produced a value. |
| **What can I do?** | Discover scoped actions on built controls and reject stale or ambiguous targets. | Declare an operation once for controls, menus, shortcuts and authorized clients. |
| **What will happen?** | Identify the local message a supported click will deliver. | Describe potential effects and try them in isolation without performing them. |
| **What changed?** | Observe selection changes and revisions. | Follow a specific input through state changes and provider results to the visible frame. |
| **How can I change it?** | Preview, approve and reverse text, weight and layout threshold edits on supported controls. | Find the right source, try a structural edit and save a reviewed patch without overwriting other work. |
| **How can I prove it?** | Replay captured views and test interactions in both native hosts. | Reproduce behavior across sizes, themes, locales, accessibility settings and timing conditions. |

In a framed [Explorer](../app/mods/explorer/main.luau), the size label
can be absent while its file row is still there. Inspect that row. A
[declared width decision](../plans/vision-why.md) can report that the
supplied 239 points fell below the 240-point minimum. If a parent supplied
only the result of its comparison, the inspector says the exact width is
unknown. Neither observation establishes whether another element covered
the row.

## The cost of a frame

At 120 Hz, a new frame is due every **8.33 milliseconds**. That's a budget
for the whole frame, not just the time spent running Luau. It isn't a claim
that every interaction completes in 8.33 ms.

We use a few rules to decide where work belongs:

- Keep blocking I/O and backend calls off the UI thread. Wake the window
  when a useful result arrives. Discard obsolete results before they can
  replace newer work.
- Track what a view actually read. Changing one inbox shouldn't require
  running the other inbox's view. An idle window should draw no frames.
- Build the rows the viewport needs. When new mail arrives above the reader,
  preserve the conversation and the offset they're reading, not the row number.
- Measure the result at the boundary the claim describes. A fast update isn't
  proof of a fast draw, and a fast draw isn't proof that the screen changed.

For example, in one [conversation-list benchmark](../plans/interaction-measurements.md),
publishing a 64-row window took a median **2.78 ms** with 200 conversations
and **2.82 ms** with 100,000. That's evidence that this part of the work
stayed nearly flat as the collection grew. It excludes native rendering and
screen presentation. The [native frame investigation](../plans/frame-work.md)
found considerable work even when no Luau view ran. Both results matter.

A performance change also has to preserve behavior. A list that scrolls
faster by losing your place is a regression.

## Ideas we carry forward

We borrow different lessons from different systems. Smalltalk, Self and
Morphic put the running object within reach. HyperCard and Emacs gave the
person using the tool a way to extend it. NeXTSTEP and AppKit separated a
command from the control that invokes it. Qt showed the value of a coherent
desktop toolkit. Elm made updates explicit. React and SwiftUI made it
natural to describe a view from state. BeOS and Erlang offer lessons in
how independent parts of a system can make progress and recover.

Our [original design notes](../plans/semantic-runtime.md) describe these
influences and the alternatives we considered. The point of putting them
together is practical: an ordinary application should remain pleasant to
use even if you never change it, and understandable when you do.

## Where to start

- **Build an app:** [Quick start](../README.md#quick-start) or [embed Moonframe in Rust](library.md).
- **Read a real interaction:** follow the [Explorer mod](../app/mods/explorer/main.luau) from `init` through `update` to `view`.
- **Try the v2 experiments:** [discover an action](../plans/live-actions.md), [explain a view](../plans/live-explain.md) or [replay a capture](../plans/capture-replay.md).
- **Evaluate the framework:** check [API stability](stability.md), [renderer coverage](rune-coverage.md) and the [v2 progress review](../plans/framework-progress.md).
