"""Build a fixed guest payload using the earlier AX and authenticated transfer helpers."""
import hashlib
from pathlib import Path
import shutil
import sys

here = Path(__file__).resolve().parent
base = Path(sys.argv[1]).resolve()
guest = base / "payload"
guest.mkdir(exist_ok=True)
(guest/"app").mkdir(exist_ok=True)
common = (here.parent/"os-guard/main.swift").read_text()

def part(start,stop):
    i = common.index(start)
    return common[i:common.index(stop,i)]

src = (part("import AppKit","func sources()") + part("let latin =", "let parentID") +
       part("enum Failure","    func focus") + part("    func buttons","    func scan") +
       part("    func check","    func click"))
src = src.replace("Thread.sleep(forTimeInterval: seconds)",
                  "RunLoop.current.run(until: Date(timeIntervalSinceNow: seconds))")
src = src.replace('["Synchronize", "Connect"].contains($0)',
                  '$0 == "Target" || $0.range(of:"^Count [0-9]+ Last (none|old|new) Bound (old|new) Draw [0-9]+$",options:.regularExpression) != nil')
src = src.replace('log(step, ["buttons": found.map { $0.summary }])',
                  'if rows.count<4 { log(step, ["buttons": found.map { $0.summary }]) }')
guard = (here.parent/"press-focus/driver.swift").read_text().split("let keyboard = current()")[1]
guard = guard.replace("arguments.count == 2", "arguments.count == 3")
guard = guard.replace("let probe = Probe(pid)", """let probe = Probe(pid)
guard let output = Int32(CommandLine.arguments[2]) else { exit(2) }
probe.channel = FileHandle(fileDescriptor:output)""")
(guest/"main.swift").write_text(src+(here/"driver.swift").read_text()+"let keyboard = current()"+guard)
if sys.argv[2:] == ["--source-only"]:
    sys.exit(0)
for arm in ("stock","prior","revised"):
    shutil.copy2(base/arm,guest/arm)
shutil.copyfile(here/"main.luau",guest/"app/main.luau")
shutil.copyfile(here/"run.py",guest/"run.py")
with (guest/"stage.sha256").open("w") as out:
    for name in ("stock","prior","revised","app/main.luau","main.swift","run.py"):
        line = hashlib.sha256((guest/name).read_bytes()).hexdigest()+"  "+name
        print(line,file=out)
        print(line)
script=(here.parent/"native-voice/transfer.py").read_text()
files='"app","gpui-parallel","rune-parallel"'
assert script.count(files)==1
(base/"send.py").write_text(script.replace(files,'"app","stock","prior","revised"'))
