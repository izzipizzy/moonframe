# Which inbox reached GPUI paint?

December 14, 2026. The [shared replay](two-inbox-replay.md) kept a
logical viewport still. In [a headless GPUI window](../crates/moonframe/src/e2e/inbox.rs)
the first right-hand prepend instead put thread 50000 where 50002 had
been, 9 points below the pane top at the avatar center. The selection
was still correct. The reader had moved back two rows.

The virtual conversation list gives rows a named action and ID but no
explicit layout key. GPUI's [scroll anchor](../crates/moonframe/src/render/list/scroll.rs)
only recognized explicit keys. Those still take precedence. An otherwise
unkeyed row can now anchor by a unique action and ID in this mount's
built rows. The list must grow and the anchor must move by that growth.
Missing or ambiguous matches and ordinary reorders give no semantic
shift. No provider lookup is needed. A large prepend beyond the built
window remains outside this guarantee.

## Evidence

Two real Luau mounts each start at 100,000 virtual conversations. Wheel
events position the lists, clicks select rows, two Up keys per pane move
the Luau cursor, and Enter activates each cursor under its own GPUI focus
handle. The right handle stays focused across both replacements. The
painted avatar positions preserve threads 50000 and 50002 with 11 and 23
points scrolled off the top. The seven intersecting row IDs, highlighted
selection and stored cursor are checked separately.

The [feeds](../crates/moonframe/src/e2e/inbox/feed.rs) use Latest workers
and versioned mailboxes. The test controls the drain order at the real
Hub and holds left 3 while draining both 2s. Left 2 causes no paint or
row reads. Each winner reads its own 39 built rows once and reaches the
next observed paint. The other source receives no reads.

One run logged these first occurrences on GPUI window 4294967297.
Frame numbers count this window's observed paints from startup. Both
numbers and worker identities are local to the run.

| Frame | Owner | Worker thread | Request | Generation |
| ---: | --- | ---: | ---: | ---: |
| 3 | left | 19 | 1 | 1 |
| 4 | right | 20 | 1 | 1 |
| 17 | right | 20 | 2 | 2 |
| 18 | left | 19 | 3 | 3 |

A test-only canvas defers a read of GPUI's painted quads until after the
scene swap. Synthetic avatar colors encode owner, stamp and thread.
The probe checks the stamp against that owner's traced build input and
records the first match on `moonframe::interaction`. The test checks
geometry against the two pane bounds. Only metadata enters the trace.
The probe never requests a frame. Direct worker triggers have no manager
dispatch ID. The fixture does not exercise provider startup, pending
effects, or worker restart.

Build history establishes the input dependency. Quad bounds reflect
layout, and the scene establishes paint. There is no observation of
platform submission, GPU completion or display presentation. No upstream
patch or timing samples were used. With wall-clock scrollbar fades and
their hold disabled in this test, one simulated idle second adds no scene,
app render, Luau evaluation or source read. No next-frame callback remains.

## Reproduce

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked -p moonframe --lib \
  --no-default-features --features markdown,alacritty,docs,messaging \
  -- e2e::inbox render::list::scroll::tests e2e::list_scroll:: render::list::sync::tests --nocapture
```

All 16 targeted tests passed. An isolated repeat produced the same
frame sequence and read counts.
