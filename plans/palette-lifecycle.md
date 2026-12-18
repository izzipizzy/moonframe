# Keeping a palette open through an edit

16 December 2026. Cairn provides a useful test of what state belongs to
the app. In the [original mounted review](mounted-review.md), all twelve
reloads closed the overlay even though the child retained its query. The
parent palette's initializer assigned `open = false` every time. Moonframe
already passes the reason for initialization to Luau.

The [change](../scripts/explorer/raw/palette-lifecycle/open.patch) preserves
`previous.open` on live reload. A fresh session starts closed, even when
restoring an open palette from storage. Other apps keep their own policy.
The [regression test](../crates/moonframe-core/src/tests/cairn.rs) loads the
whole shipped app with its Projects dependency. It starts closed, reloads
open, reloads closed, saves open and starts a new workspace from those
saved bytes. The final check requires the overlay to start closed again.

## An input that straddles the reload

[Before](../scripts/explorer/figures/palette-closed.png) ·
[After](../scripts/explorer/figures/palette-kept.png) ·
[Events](../scripts/explorer/palette-lifecycle/events.json) ·
[Raw logs and input hashes](../scripts/explorer/raw/palette-lifecycle/)

At 0.30 seconds tap the status bar, type `ses` at 0.65, reload at
1.25 with Command-R and type `sion` at 1.95 without tapping again.
At 2.30 the previous version shows the Home screen. The changed one
shows a single query, `session`, with two matches and the caret after
the final letter. Both pairs of captures reproduced byte for byte.
These are Rune headless script events and an explicit full reload.
They do not measure OS keyboard delivery, a file watcher, approval
latency or continuous visibility between frames.

Use the same local Rune snapshot binary as [the tab captures](tab-actions.md).
The [driver](../scripts/explorer/palette-lifecycle/capture.py) copies Cairn
and its components into a temporary directory. It adds a menu binding
for the real reload command to both copies. No provider folders or user
profile are loaded. The only difference between runs is the palette
initializer. The control uses the prior source snapshot. The file
manifest describes the changed copy and identifies the control snapshot.

```sh
python3 -B scripts/explorer/palette-lifecycle/capture.py target/tabs-shot/rune NEW_OUTPUT_DIR
cargo test --locked --offline -p moonframe-core --lib tests::cairn::
just types examples/cairn
```

The first pilot lacked sibling mods and showed load errors. A second
pilot included the mods but used a narrow window and no reload. Their
logs are `shot.log` and `tap.log`. The first complete runs are `cycle.log`
and `previous.log`. The reproduction used `kept.log` and `closed.log`.
The renderer forces frames during these exports, so timings in these
logs are diagnostic only.
