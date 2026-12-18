# Commit a reviewed edit in a disposable project

The [review flow](reviewed-edits.md) ends with an opaque `ApprovedPatch`.
Only the host receives it. The host can discard the patch, export a diff,
or consume the approval in a [worker](../crates/moonframe-providers/src/source_files.rs).
The private client has no method to select a file, submit bytes or commit.
The editor's normal Save queue and overlay rules are unchanged.

For an [independently authored local change](files-native-review.md)
the host can also use `ModuleReview`. This binds a mounted draw to
the module it loaded and verifies the source path on the worker.
The host authorizes the whole module and each direction separately.
The peer protocol remains restricted to its configured offers.

## Host contract

Create a private temporary project and copy the module into it before
opening the workspace. Verify that the picked module loaded from the copy.
Keep its canonical root and allowed owner on the trusted side. For the
[trial](../crates/moonframe-docs/examples/review_hint/trial.rs) the host
passes the temporary app root and `DEVTOOLS`.

```rust
let done = commit_reviewed(app_root, DEVTOOLS, approved, wake)?;
```

Submission starts a one-shot worker. Keep the project alive and consume
the result with `try_recv` after the wake, or wait off the UI thread.
Dropping the receiver cannot cancel a submitted write. On timeout or
disconnection, keep the project until the outcome is known.

The worker accepts an existing `mods/<owner>/main.luau` for the same
plain module name as the approval. The root must be strictly below the
canonical system temporary directory. The host is responsible for choosing
a disposable copy there. The worker walks each directory by descriptor
without following links and rechecks the module directory's identity
after staging. It refuses a symlink, hard-linked file, special file,
shell, instance, parent traversal or installed bundle. Both sources are
bounded by `MAX_SOURCE`.

## What happens during a competing save

The [implementation](../crates/moonframe-providers/src/source_files/commit.rs)
adapts the move-aside strategy from [the docs editor](../crates/moonframe-docs/src/lib.rs).
An unconditional second exchange during rollback could displace a newer
save. Here every move requires a vacant destination, including recovery.
On macOS and Linux the worker uses `rustix` exclusive rename. Filesystems
must support [no-replace rename](https://man7.org/linux/man-pages/man2/rename.2.html).
Unsupported platforms and operations fail closed.

1. Compare the current source to the entire approved baseline. Stage
   only the bytes returned by `ApprovedPatch::apply_to` in a new private
   directory beside the module and verify the staged contents.
2. Move the current entry to `.*.devtools/previous`. Compare the bytes
   actually displaced, including changes outside the reviewed line.
   If they differ, restore that entry exclusively and report a conflict.
3. If they match, publish the staged file exclusively. A competing save
   that already filled the slot stays there. If restoration also fails,
   report `CommitError::Recovery`. Keep the whole project and inspect
   `previous` alongside the current entry. Check for links before reading
   recovery files. Never blindly retry or overwrite the newer entry.

There is a short interval with no `main.luau`. A watcher may report
removal first. Wait for the receipt, then check the actual file and the
reloaded view. Success proves publication at one instant. A later writer
can determine what reaches the next draw.

Private staging directories live until the host removes the disposable
tree. Keeping the original inode preserves late writes through already
open descriptors in `previous`. Those writes cannot be merged automatically.
The host must control the project directories and staging area. This is
designed for competing saves to the module, without isolation against
arbitrary same-account tampering, crash durability or metadata preservation.

## Verification

```sh
cargo test --locked -p moonframe-providers --lib -- source_files:: window_agent::tests::save::proposals
```

The [filesystem tests](../crates/moonframe-providers/src/source_files/commit/tests.rs)
drive a real Luau module through proposal and approval, deny a peer commit,
and check worker wakeup, linked paths, a moved directory, conflicting
bytes, a missing target and changed staging contents. They force competing
saves at the publication and restoration boundaries, race a separate
writer in twenty temporary projects and append through an old descriptor.
The targeted macOS run passed all 26 source and review tests. The
[two-process example](review-session.md) covers the separate reload step.
