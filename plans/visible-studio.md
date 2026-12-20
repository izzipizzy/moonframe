# What the reviewer actually sees

On 17 December 2026 we replayed two synthetic applications using the
[checked preview](visible-review.md). A person can use the same window.
The recorded decisions here came from the test driver.

![GPUI Explorer review](../scripts/explorer/figures/visible-studio/gpui-proposal.png)

## GPUI

In a 1280 × 840 headless window at 1×, the [pointer driver](../crates/moonframe/src/studio_window.rs)
picked main.rs in a 239 pt pane. The file size was hidden. It requested
**Stack when narrow**, rejected the change and checked that the file
bytes stayed identical. It asked again. The visible proposed title and
size began at (570, 486) and (570, 513). Clicking the size left the ticket
alone. Approval wrote different bytes, and the live row showed 12 KB.

The test opened docs, selected notes.txt and saw 2 KB. It requested a
fresh undo at this selection. The original source returned byte for byte,
the size disappeared, and the new selection and expanded folder survived.
See [applied](../scripts/explorer/figures/visible-studio/gpui-applied.png),
[inverse](../scripts/explorer/figures/visible-studio/gpui-inverse.png),
[restored](../scripts/explorer/figures/visible-studio/gpui-restored.png)
and the [event record](../scripts/explorer/raw/visible-studio/gpui.log).

The [first write](../scripts/explorer/raw/visible-studio/no-watcher.log)
succeeded on disk while the old row stayed visible. Test windows disable
automatic watching. Registering the filesystem watcher exposed
[a staging event](../scripts/explorer/raw/visible-studio/watch-temporary.log)
before the source event. The driver now waits for the specific path, full
reload and inspected geometry. A successful write alone cannot pass.

## Rune

![Rune Inbox review](../scripts/explorer/figures/visible-studio/rune-inbox.png)

The scripted replay used the same example and surface dimensions. See
[Explorer proposal](../scripts/explorer/figures/visible-studio/rune-proposal.png)
and [Explorer after undo](../scripts/explorer/figures/visible-studio/rune-restored.png).
The [final Inbox frame](../scripts/explorer/figures/visible-studio/rune-inbox-restored.png)
shows “Yes, I will try stripes.” still in the composer. The recordings
exercise synthetic data, local requests and private temporary projects.
The different sample palettes are intentional. No cross-renderer pixel
identity, system input, model quality or human preference was measured.

The [capture directory](../scripts/explorer/figures/visible-studio) also
retains both original Explorer proposal frames from before this integration.
The [Rune logs](../scripts/explorer/raw/visible-studio) include forced frame
statistics. The original and revised Explorer proposal captures took
119.7 and 8.7 ms for GPU initialization respectively. These single captures
had different startup conditions and cannot establish a speedup.

## Reproduce

Run from the checkout on a Mac with a working headless GPU. Use a new
output directory. The manual test writes screenshots there.

```sh
unset MOONFRAME_STUDIO_MODEL
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
export MOONFRAME_STUDIO_SHOTS="$(mktemp -d)"
cargo test --locked --offline -j2 -p moonframe --no-default-features \
  --features markdown,alacritty,docs,messaging,studio,capture --lib -- \
  studio_window::review_from_pointer --ignored --nocapture --test-threads=1
cargo build --locked --offline -j2 -p moonframe-rune --example live_studio
for pair in explorer:6.5 explorer:28 inbox:3 inbox:24; do
  app=${pair%:*}
  MOONFRAME_CAPTURE_DELAY=100 target/debug/examples/live_studio --no-user \
    --snap "$MOONFRAME_STUDIO_SHOTS/$pair.png" --size 1280x840 --scale 1 \
    --script "examples/live-studio/replay/$app.json" --at "${pair#*:}"
done
```
