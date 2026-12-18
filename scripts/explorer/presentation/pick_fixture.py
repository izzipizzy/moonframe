"""Prepare the second-row Inspect command in the guest's private app copy."""

from pathlib import Path

source = Path("inbox.luau").read_text()
row = "                return ui.row {"
if source.count(row) != 1:
    raise ValueError("unexpected fixture")
Path("app/mods/inbox/main.luau").write_text(source.replace(row, '''                if i == 2 then
                    return ui.row { height = 48, command = "inspect", ui.text("Pick a row") }
                end
''' + row))
