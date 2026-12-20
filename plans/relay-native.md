# Relay on two headless hosts

17 December 2026, checkout 3315d225 with the concurrent runtime and
preview changes. All twelve cases passed. Moving the timestamp below
the conversation name changed the image at **260 pt**. At **280 and
320 pt** it stayed inline and the before and after images matched.
In this first run GPUI still painted twice per virtual second after
blur. The [activation control](relay-idle.md) isolated the cause.
The [integrated run](relay-integrated.md) adds a fresh client, an
active simulated window and a blocked socket writer. The reproduction
commands below run that updated test.

## What ran

The [shared operator](../crates/moonframe/src/e2e/relay_shared.rs)
copies the real Relay sidebar, stylesheet and six components into a
private app. The only shell layout is a fixed-width column in an
800 × 600 window. The sidebar measures its own width. Both hosts
receive Example and Bea with synthetic timestamps, summaries and
selection. No real Relay process or user profile is involved.

* A read-only window agent handles one status request. The test leaves
  its reply unread and keeps the client's stream worker waiting on a
  private Unix socket until after the idle sample. This exercises a
  silent peer, without filling a socket buffer or saturating the queue.
* One host grant covers the sidebar and its synthetic input. The test
  inspects the measured width, threshold and winning branch. The row
  has a local action and no public semantic action. The operator knows
  the editable constant and supplies the whole trusted source change
  from 0 to 280. This test does not establish client discovery.
* A worker runs the real candidate. Each host opens the resulting
  inert workspace, checks the absence of click actions and tries a row
  click. The live workspace revalidates the review against the source
  read after preview. The writer and native source watcher deliver the
  change. The name and time boxes must match the preview within each
  host after removing the vertical offset from the static search field.
  The preview row starts 7.5 pt higher on GPUI and 9 pt higher on Rune.
* Type `b`, check the private search request, publish the new query,
  click Bea, check the private selection request and publish the new
  selection. GPUI observes native provider delivery. Rune reads the
  workspace outbox. The operator supplies both resulting snapshots.
  Refocus search and review the inverse with these newer inputs. The
  original bytes, filtered list, selection and field focus survive.
  Backspace then delivers an empty search on both hosts.
* Each width runs with sidebar view tracing off and on during user
  work. The tests verify history presence and set the same option
  again after reload for idle. Geometry collection is separate.
  GPUI briefly enables tracking for each observation and disables it
  before input and accessibility reads. Rune reads drawn elements.
  The debug elapsed times cover the full synthetic search and selection
  sequence including forced settling. They cannot measure individual
  frame latency or isolate tracing overhead.

## Evidence by boundary

[GPUI driver](../crates/moonframe/src/e2e/relay.rs) and
[log](../scripts/explorer/raw/relay-native/GPUI.log) ·
[Rune driver](../crates/moonframe-rune/src/tests/relay.rs) and
[log](../scripts/explorer/raw/relay-native/Rune.log).

| Observation | GPUI | Rune |
| --- | --- | --- |
| Live accessibility row | Button, B Bea 9:42 Bye, Click | Button, B Bea 9:42 Bye, Click |
| Search | Keyboard exercised, no text input role in debug tree | Keyboard exercised, TextInput in AccessKit |
| Inert accessibility | No Click | No Click or TextInput |
| Draw evidence | Tracked geometry and independent canvas paint counter | Visible geometry and runtime commits |
| Changed pixels, 260 pt apply / undo | 35,180 / 26,394 | 9,259 / 6,912 |
| Changed pixels, 280 and 320 pt | 0 / 0 | 0 / 0 |
| Display presentation | Unavailable | Unavailable |

Pixel results were identical with either tracing setting. GPUI's
TestAppContext lacks a GPU. A separate HeadlessAppContext reopens
the same private source and data before and after each write, validates
the checked state and compares full screenshots. Rune renders the
live runtime's paint instances into an offscreen target at 1× and
compares the pane below y=130 to exclude the search caret. Counts
are meaningful within those pairs only. Neither measures scanout.

The motion control advances eight 125 ms steps per phase. GPUI counted
zero paints before input, two with focused search and two after the
search handle lost focus. With a steady cursor policy and another
settling interval, it recorded zero paints and zero Luau views.
The default post-blur paints need investigation. Rune reported ongoing
animation on zero, one and zero frame calls respectively. Eight idle
polls requested no work and eight more forced frames produced no
commits, views, ongoing animation or wake deadline. A forced frame
call and a naturally scheduled draw are different observations.

[Failed and intermediate runs](../scripts/explorer/raw/relay-native/pilots.log)
include the original 259 pt GPUI measurement inside the right border.
Runtime moved measurement outside the styled box. A temporary extra
point then read 261 and was removed. The inspector itself advertised
clickable tools, so the accessibility sample now excludes the picker.
Repeated test windows reused measurement history, hence one thread
per GPUI case. GPUI startup also lost inert styles until preview
protected the static workspace from root reconciliation. The direct
entry capture lacked the required timestamp, so the final pixel
replay uses the full app. Later pilots separated caret activity from
settled idle and checked the actual search handle for loss of focus.

## Reproduce

Run from the checkout on macOS with a headless GPU. Omit
`MOONFRAME_RELAY_PIXELS` for CPU-only checks. GPUI can also omit
`capture` in that mode.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 MOONFRAME_RELAY_PIXELS=1
cargo test --locked --offline -j2 -p moonframe --no-default-features --features markdown,alacritty,docs,messaging,studio,capture --lib -- e2e::relay:: --nocapture --test-threads=1
cargo test --locked --offline -j2 -p moonframe-rune --lib -- tests::relay:: --nocapture --test-threads=1
```

An isolated visible VM still needs to check real window activation,
IME input, OS accessibility focus and announcements, and whether
post-blur paints persist under the native event loop. Repeat with
default and steady cursors, inspection off and on, and a blocked
socket writer. Physical input-to-display latency requires a visible
display and verified presentation timestamps or external measurement.
No VM or visible window was used here.
