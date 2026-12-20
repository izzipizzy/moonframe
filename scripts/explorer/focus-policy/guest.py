"""Stage a GPUI binary, native NSButton control and an external AX probe."""
import hashlib
from pathlib import Path
import shutil
import sys

here = Path(__file__).resolve().parent
root = Path(sys.argv[1]).resolve()
guest = root / "payload"
guest.mkdir(exist_ok=True)
common = (here.parent / "os-guard/main.swift").read_text()

def part(start, stop):
    i = common.index(start)
    return common[i:common.index(stop,i)]

source = (part("import AppKit", "func sources()") + part("let latin =", "let parentID") +
          part("enum Failure", "    func focus") + part("    func buttons", "    func scan") +
          part("    func check", "    func guardPath"))
source = source.replace('["Synchronize", "Connect"]','["Before","Target","After","Switch"]')
source = source.replace("            for child in attr(node, kAXChildrenAttribute)",
    '''            if attr(node, kAXRoleAttribute) as? String == kAXTextFieldRole,
               let frame = bounds(node) {
                found.append(Button(node: node, name: "Field", frame: frame))
            }
            for child in attr(node, kAXChildrenAttribute)''')
source = source.replace("Thread.sleep(forTimeInterval: seconds)", "RunLoop.current.run(until: Date(timeIntervalSinceNow: seconds))")
source = source.replace("pause(0.55)", "pause(0.18)")
source = source.replace('log(step, ["buttons": found.map { $0.summary }])',
                        'if rows.count < 5 { log(step, ["buttons": found.map { $0.summary }]) }')
guard = (here.parent / "press-focus/driver.swift").read_text().split("let keyboard = current()")[1]
(guest / "main.swift").write_text(source + (here/"driver.swift").read_text() + "let keyboard = current()" + guard)
shutil.copy2(root/"revised", guest/"app")
shutil.copy2(here/"native.swift", guest/"native.swift")
runner = (here.parent/"overlap-press/run.py").read_text()
runner = runner.replace('names = {"Back","Front","Custom","Explicit","Shield","Shared","Glass","Parent","Child"}',
    'names = {"enabled true","enabled false"} | {k+" "+n for k in ("click","focus") for n in ("Before","Target","After","Switch")}')
runner = runner.replace('binary=digest(arm)', 'binary=digest("native" if arm=="native" else "app")')
runner = runner.replace('["./"+arm]', '["./native" if arm=="native" else "./app",arm]')
runner = runner.replace('("custom","revised")','("semantic","guarded","native")')
(guest/"run.py").write_text(runner)
names = ["app","native.swift","main.swift","run.py"]
with (guest/"stage.sha256").open("w") as out:
    for name in names:
        line = hashlib.sha256((guest/name).read_bytes()).hexdigest()+"  "+name
        print(line,file=out)
        print(line)
script=(here.parent/"native-voice/transfer.py").read_text()
files='"app","gpui-parallel","rune-parallel"'
assert script.count(files)==1
(root/"send.py").write_text(script.replace(files,'"app","native.swift"'))
