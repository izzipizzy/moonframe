"""Assemble a fresh guest-only project for native-voice/transfer.py."""
import hashlib
from pathlib import Path
import shutil
import sys

here = Path(__file__).resolve().parent
repo = here.parents[2]
out = Path(sys.argv[1])
app = out / "app"
for folder in ("components", "mods/sidebar", "providers/relay"):
    (app / folder).mkdir(parents=True)
for path in ("mods/sidebar/main.luau", "style.luau"):
    shutil.copyfile(repo / "examples/relay" / path, app / path)
for name in ("avatar", "conversation-list", "count-bubble", "kbd", "pill-tabs", "search-field"):
    path = f"components/{name}.luau"
    shutil.copyfile(repo / "app" / path, app / path)
(app / "main.luau").write_text("""return mod {
    view = function()
        return ui.column { grow=true, gap="none",
            ui.row { height=84, shrink=false, ui.text("Search test") },
            ui.row { grow=true, gap="none",
                ui.column { width=260, shrink=false, ui.mount "sidebar" },
            },
        }
    end,
}
""")
(app / "providers/relay/provider.toml").write_text(
    'kind = "process"\ncommand = ["python3", "-B", "worker.py"]\nstart = "always"\n'
)
shutil.copyfile(here / "worker.py", app / "providers/relay/worker.py")
shutil.copyfile(here / "run.py", out / "run.py")
for engine in ("gpui-parallel", "rune-parallel"):
    shutil.copy2(out.parent / engine, out / engine)
shared = (here.parent / "os-guard/main.swift").read_text()


def section(start, end):
    index = shared.index(start)
    return shared[index:shared.index(end, index)]


helpers = (section("import AppKit", "func sources()")
           + 'func supported() -> Bool { ["com.apple.keylayout.US", "com.apple.keylayout.French"].contains(current()) }\n'
           + section("enum Failure", "    func buttons")
           + section("    func check", "    func click")
           + section("    func key", "    func ime"))
helpers = helpers.replace("let jp = current() == japanese", "guard supported() else { throw Failure.inputSource }")
helpers = helpers.replace('"jp": current() == japanese', '"supportedLayout": supported()')
helpers = helpers.replace('"jp": jp', '"supportedLayout": supported()')
helpers = helpers.replace("Thread.sleep(forTimeInterval: seconds)",
                          "RunLoop.current.run(until: Date(timeIntervalSinceNow: seconds))")
(out / "main.swift").write_text(helpers + (here / "probe.swift").read_text())
with (out / "stage.sha256").open("x") as log:
    for path in sorted(out.rglob("*")):
        if path.is_file() and path.name != "stage.sha256":
            print(hashlib.sha256(path.read_bytes()).hexdigest(), "", path.relative_to(out), file=log)
