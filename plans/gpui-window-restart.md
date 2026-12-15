# Two GPUI windows across a worker restart

The [headless test](../crates/moonframe/src/e2e/inbox/restart.rs) opens a
second main window after the first publication. It gets the cached value
from the same Hub. Its first traced key update reads the original worker
identity and revision without another provider wake.

Hold the old worker's second wake after publication, then drop the worker.
Start a fresh `Latest` worker with a separate versioned mailbox under the
same name. Both second results carry request 2, generation 2, with distinct
thread IDs. Dropping the old worker cancels its revision. The mailbox checks
cancellation when the Hub drains it. Worker IDs let us distinguish the two
results in the test.

The marker color comes from the Luau view's provider input. Its width in
points encodes the local Enter count. The two windows have distinct GPUI
IDs and retain their own focus handles.

| Checkpoint | First window | Late joiner |
| --- | --- | --- |
| Enter in second window | Yellow 80 | Yellow 90 |
| Replacement starts | Blue 80 | Blue 90 |
| Replacement 2 accepted | Green 80 | Green 90 |
| Old 2 drained | Green 80 | Green 90 |
| Enter twice in first window | Green 100 | Green 90 |

Draining the red result left it unaccepted and added zero Luau evaluations
and zero app renders in either window. The test compares each traced build
input with the worker revision and separately reads opaque quads from
GPUI's last painted scene, checking their centers against the reader and
viewport. It samples settled scenes. It measures neither platform submission
nor display presentation. Direct worker triggers bypass manager dispatch
and `Providers::restart`. The existing test hook controls only when the Hub
routes each event.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 timeout 265 cargo test --locked \
  -p moonframe --lib --no-default-features --features markdown,alacritty,docs,messaging \
  -- e2e::inbox::restart --nocapture
```

The focused run passed (1 passed, 0 failed).
