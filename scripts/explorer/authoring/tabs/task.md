# Pinned sessions

Fix the owner in main.luau. Only edit this file and write your reasoning in
NOTES.md. Leave the strip, visible labels, tab IDs and existing controls in
place. The selected tab can be pinned and unpinned. Unpinned tabs, including
new ones, must still close normally.

A pin must prevent closing through the pointer, the selected tab's shortcut
and scoped clients. Keep the same public targets and declare unavailable
ones with reason `unavailable`. Use one guard and the starter's update style.
Keep state private. Handle messages queued before a pin changes. After
moving the first tab to the end, keep selection by ID and let the runtime
reject old client revisions. Closing a background tab must preserve selection.
Closing the selected tab picks its next neighbor, then its previous one.

In NOTES.md explain which input controls availability, how dispatch stays
safe after changes, what public inspection can establish and what you would
verify in a real window. Do not add dependencies or change other files.
