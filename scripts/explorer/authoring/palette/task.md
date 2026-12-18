# Palette maintenance

Change how the command palette explains an unavailable command. In all four
built-in looks, when a disabled command has a nonempty disabled_reason, put
"Unavailable: " followed by that reason in its detail text. If it also has
nonempty detail, keep the detail first and join the two with " · " (spaces
around a middle dot). For example, "Local · Unavailable: Save first".
Otherwise keep existing behavior. Never display a reason on an enabled row.
Apply this to private and public commands. Keep the reason out of search
and public metadata. Preserve filtering, ordering, highlight, click, Return,
semantic invocation and parent delivery. Do not hard-code sample data.

Edit only command-palette.luau. Add EXPLANATION.md describing why Run B is
unavailable, where the display comes from, what the parent receives, what
an agent can discover, how to undo the change, and what needs verification.
parent.luau shows sample inputs. You have four minutes and one submission.
Stay in this directory. Read and edit files only. No other projects, history,
memory, agents, network, windows, tests or execution of project code. The
coordinator checks the submission after you finish. Reply DONE when ready.
