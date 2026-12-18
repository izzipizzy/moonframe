"""Generate two complementary, independently editable sets of Luau owners."""

from pathlib import Path
import re
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
TASKS = ("settings", "grid", "search", "dialog", "tree", "editor")


def starter(task, declared):
    source = (HERE / f"{task}.luau").read_text()
    if not declared:
        return source
    spec = """local command = ui.declare_action {
	action = target.action,
	id = target.id,
	available = available,
	effects = {},
}

"""
    source = source.replace("return mod<<", spec + "return mod<<")
    source = source.replace("msg.action == target.action and msg.id == target.id", "command.matches(msg)")
    source = source.replace("and available(s) then", "and command.available(s) then")
    source, count = re.subn(
        r'ui.action\(target.action, target.id, ui.button \{ ("[^"]+"), disabled = not available\(s\) \}\)',
        r'command.button(s, ui.button { \1 })', source,
    )
    if count != 1:
        raise ValueError(f"missing button for {task}")
    return source


def prepare(dest, declared):
    if not set(declared) <= set(TASKS) or len(set(declared)) != 3:
        raise ValueError("choose three distinct tasks for the first author")
    for i in range(2):
        folder = dest / str(i)
        folder.mkdir(parents=True)
        (folder / "TASK.md").write_bytes((HERE / "task.md").read_bytes())
        (folder / ".luaurc").write_bytes((ROOT / "app/.luaurc").read_bytes())
        for task in TASKS:
            (folder / f"{task}.luau").write_text(starter(task, (task in declared) != bool(i)))


if __name__ == "__main__":
    prepare(Path(sys.argv[1]), sys.argv[2:])
