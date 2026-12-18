"""Adapt the two original workloads in scratch. Fail if their anchors change."""
from pathlib import Path
import shutil
import sys

here = Path(__file__).resolve().parent
kit = here.parent
work = Path(sys.argv[1]).resolve()
src = work / "scripts/explorer"
src.mkdir(parents=True, exist_ok=True)
for folder in ("binding-cost", "binding-window"):
    shutil.copytree(kit / folder, src / folder)
for name in ("binding-suite", "button-interrupt", "os-guard", "press-focus", "native-voice", "presentation"):
    (src / name).symlink_to(kit / name)
for name in ("Cargo.lock", "crates"):
    (work / name).symlink_to(kit.parents[1] / name)


def adapt(file, old, new):
    path = src / file
    text = path.read_text()
    assert old in text, (file, old)
    path.write_text(text.replace(old, new))


for file in ("binding-window/stage.py", "binding-cost/build.py", "binding-window/proof.py"):
    adapt(file, "gesture-bindings", "binding-suite")
adapt("binding-window/build.sh", "-j 8", "-j 2")
for file in ("binding-window/guest.py", "binding-window/run.py"):
    adapt(file, '"prior",', "")
adapt("binding-window/proof.py", '    "prior": (base / "gpui", "focus-policy", "lifecycle"),', "")

# Keep the first nine trials intact. Append the upstream release contract and
# an interrupted control, with an observed matching Space up in both.
driver = "binding-window/driver.swift"
adapt(driver, '"repeat_gap","repeat_only"]', '"repeat_gap","repeat_only","cross","cross_gap"]')
adapt(driver, 'let interrupted = name == "interrupt" || name == "repeat_gap"',
      '''let cross = name == "cross" || name == "cross_gap"
                let interrupted = name == "interrupt" || name == "repeat_gap" || name == "cross_gap"''')
adapt(driver, 'let replaces = name == "replace" || interrupted',
      'let replaces = name == "replace" || interrupted || cross')
adapt(driver, "                try edge(pointer,false,point)\n                held=false",
      '''                if cross {
                    guard front, current()==keyboard,
                          let release=CGEvent(keyboardEventSource:nil,virtualKey:36,keyDown:false)
                        else { throw Failure.event }
                    release.flags=[]
                    log("postReturnUp", ["trial":name,"code":release.getIntegerValueField(.keyboardEventKeycode)])
                    release.post(tap:.cghidEventTap)
                    pause(0.235)
                    try snapshot("return_up")
                }
                try edge(pointer,false,point)
                held=false''')

adapt("binding-cost/proof.py", 'digest(here.parent / "gesture-bindings/bindings.rs")',
      'digest(base.parent / "live/revised-gpui" / info["changed"][1])')

# Restore the guest foreground application as well as the cursor after both runs.
(src / "reader-hosts").symlink_to(kit / "reader-hosts")
adapt("binding-window/guest.py", 'with (guest/"stage.sha256").open("w") as out:',
      '''shutil.copyfile(here.parent/"reader-hosts/session.swift",guest/"session.swift")
with (guest/"stage.sha256").open("w") as out:''')
adapt("binding-window/guest.py", '"app/main.luau","main.swift","run.py"',
      '"app/main.luau","main.swift","run.py","session.swift"')
adapt("binding-window/guest.py", 'files,\'"app","stock","revised"\'',
      'files,\'"app","stock","revised","session.swift"\'')
