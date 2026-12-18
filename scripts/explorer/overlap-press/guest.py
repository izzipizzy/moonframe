"""Prepare a guest-only AXPress driver using the existing ownership checks."""
import hashlib
import shutil
from pathlib import Path
import sys

here = Path(__file__).resolve().parent
root = Path(sys.argv[1]).resolve()
guest = root / "payload"
guest.mkdir(exist_ok=True)
source = (here.parent / "os-guard/main.swift").read_text()

def section(a,b):
    start=source.index(a)
    return source[start:source.index(b,start)]

swift = (section("import AppKit","func sourceID") + section("enum Failure","    func focus")
         + section("    func buttons","    func scan") + section("    func press","    func guardPath"))
swift = swift.replace('["Synchronize", "Connect"]','["Back","Front","Custom","Shield","Parent","Child","Shared","Glass"]')
swift = swift.replace("Thread.sleep(forTimeInterval: seconds)", "RunLoop.current.run(until: Date(timeIntervalSinceNow: seconds))")
(guest/"main.swift").write_text(swift + (here/"driver.swift").read_text())
shutil.copyfile(here/"run.py",guest/"run.py")
for arm, folder in [("custom","custom"), ("revised","after")]:
    shutil.copy2(root/folder/"probe-app",guest/arm)

with (guest/"stage.sha256").open("w") as out:
    for name in ("custom","revised","main.swift","run.py"):
        line = hashlib.sha256((guest/name).read_bytes()).hexdigest()+"  "+name
        print(line,file=out)
        print(line)

script=(here.parent/"native-voice/transfer.py").read_text()
files='"app","gpui-parallel","rune-parallel"'
assert script.count(files)==1
(root/"send.py").write_text(script.replace(files,'"custom","revised"'))
