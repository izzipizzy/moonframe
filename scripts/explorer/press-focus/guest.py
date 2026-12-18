"""Build the two private guest payloads from previously exercised AX helpers."""
import hashlib
from pathlib import Path
import shutil
import sys

here = Path(__file__).resolve().parent
root = Path(sys.argv[1]).resolve()
guest = root / "payload"
guest.mkdir(exist_ok=True)
common = (here.parent/"os-guard/main.swift").read_text()
def part(start, stop):
    i = common.index(start)
    return common[i:common.index(stop,i)]

source = (part("import AppKit", "func sources()") + part("let latin =", "let parentID") +
          part("enum Failure", "    func focus") + part("    func buttons", "    func scan") +
          part("    func check", "    func guardPath"))
source = source.replace('["Synchronize", "Connect"]',
    '["Plain","Explicit","OptIn","Keep","Parent","Child","Front","Back","Disabled"]')
source = source.replace('            for child in attr(node, kAXChildrenAttribute)',
    '''            if attr(node, kAXRoleAttribute) as? String == kAXTextFieldRole,
               let frame = bounds(node) {
                found.append(Button(node: node, name: "Draft", frame: frame))
            }
            for child in attr(node, kAXChildrenAttribute)''')
source = source.replace("Thread.sleep(forTimeInterval: seconds)", "RunLoop.current.run(until: Date(timeIntervalSinceNow: seconds))")
source = source.replace("pause(0.55)","pause(0.22)")
(guest/"main.swift").write_text(source + (here/"driver.swift").read_text())
for arm in ("custom","revised"):
    shutil.copy2(root/arm, guest/arm)
runner = (here.parent/"overlap-press/run.py").read_text()
runner = runner.replace("import hashlib", "import hashlib\nimport re")
runner = runner.replace('names = {"Back","Front","Custom","Explicit","Shield","Shared","Glass","Parent","Child"}',
    'labels = "Draft|Plain|Explicit|OptIn|Keep|Parent|Child|Back|Front|Disabled|None"')
runner = runner.replace("if name in names:",'if re.fullmatch(rf"(focus|edit|click|listener) ({labels}) ({labels}) seedd*",name):')
runner = runner.replace("timeout=30","timeout=48")
(guest/"run.py").write_text(runner)
with (guest/"stage.sha256").open("w") as out:
    for name in ("custom","revised","main.swift","run.py"):
        line = hashlib.sha256((guest/name).read_bytes()).hexdigest()+"  "+name
        print(line,file=out)
        print(line)

script=(here.parent/"native-voice/transfer.py").read_text()
files='"app","gpui-parallel","rune-parallel"'
assert script.count(files)==1
(root/"send.py").write_text(script.replace(files,'"custom","revised"'))
