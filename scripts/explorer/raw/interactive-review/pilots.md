The first builds embedded the full Cairn main file without its other mods.
Both --check commands succeeded. The lead reported missing sidebar, home
and workbench panes in both guest windows and an unsupported GPUI
--foreground launch. The final builds use the instruction shell, reject
--foreground and retain the original palette and control. The lead holds
the guest captures separately. Binary hashes appear in the build logs.
For each final host, empty arguments, --no-user --foreground and
--no-user --user exited 1 before launch. See interactive-cli-boundaries.log.

The first GPUI test pilot asserted the inspector frame immediately after
the watcher while inspection was disabled. A write was observed, then the
test failed. The second checks the first recorded label after the watcher
against the reported frame number. Rune passed on its first pilot. Pilot
logs are retained separately and excluded from the numbered samples.
Only the latter bind source hashes and lib-test executable digests.
