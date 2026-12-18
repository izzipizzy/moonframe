"""Build a small payload to add to the reserved guest's private perf stage."""
import hashlib
from pathlib import Path
import sys

here = Path(__file__).resolve().parent
native = here.parent / "native-acceptance"
repo = here.parents[2]
out = Path(sys.argv[1])
(out / "app/providers/gate").mkdir(parents=True)


def write(path, text):
    (out / path).write_text(text)
    print(hashlib.sha256(text.encode()).hexdigest(), path)


def splice(src, before, after):
    if src.count(before) != 1:
        raise ValueError(before)
    return src.replace(before, after)


guard = (repo / "crates/moonframe-core/fixtures/guard-visibility.luau").read_text()
# Preserve both original buttons, guard and counter. Add a native control below them
# for the state transition and report each actual update to the existing process sink.
guard = splice(guard, '    end,\n    view =', '''        return state, { { to = "provider:gate", msg = {
            count = state.received, online = state.online,
        } } }
    end,
    view =''')
guard = splice(guard, '            ui.text("Received " .. state.received),',
               '''            ui.text("Received " .. state.received),
            ui.button { "Connect", msg = "connect" },''')
write("guard.luau", guard)
write("ime.luau", (native / "main.luau").read_text())
write("app/providers/gate/provider.toml",
      'kind = "process"\ncommand = ["python3", "-B", "worker.py"]\nstart = "always"\n')
worker = (native / "worker.py").read_text()
write("app/providers/gate/worker.py", splice(worker, '        if isinstance(value, dict):',
      '''        if isinstance(value, dict) and set(value) == {"count", "online"}:
            value = {"count": int(value["count"]), "online": bool(value["online"])}
        elif isinstance(value, dict):'''))
for name in ("main.swift", "observe.swift", "run.py"):
    write(name, (here / name).read_text())
