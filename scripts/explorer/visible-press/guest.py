"""Build one guest payload for both policies from the verified native-voice harness."""
import hashlib
from pathlib import Path
import shutil
import sys

here = Path(__file__).resolve().parent
previous = here.parent / "native-voice"
out = Path(sys.argv[1]).resolve()
gate = out / "app/providers/gate"
gate.mkdir(parents=True)

def once(text, old, new):
    assert text.count(old) == 1, old
    return text.replace(old, new)

def section(text, start, end):
    i = text.index(start)
    return text[i:text.index(end, i)]

def swap(text, start, end, fragment):
    return once(text, section(text,start,end), (here / fragment).read_text())

names = ("Target","Neighbor","First","Second","Third","Fourth","Lock","Move","Remove","Reuse","Alpha","Beta","Delta","Gamma")
labels = ", ".join('"' + name + '"' for name in names)
(gate / "provider.toml").write_text('kind = "process"\ncommand = ["python3", "-B", "worker.py"]\nstart = "always"\n')
(gate / "worker.py").write_text(f'''import json,os,sys,time
with open(os.environ["NATIVE_EVENTS"], "x") as sink:
    for line in sys.stdin:
        name = json.loads(line)["message"]
        if name in ({labels}):
            print(json.dumps([time.time_ns() // 1000, name]), file=sink, flush=True)
''')
shutil.copyfile(here / "main.luau", out / "app/main.luau")
launch = (previous / "run.py").read_text()
launch = once(launch,'record = dict(engine=engine,','record = dict(policy=policy, engine=engine,')
launch = once(launch,'    mode = sys.argv[1]', '''    policy = sys.argv.pop(1)
    assert policy in ("before","after")
    os.environ.pop("VISIBLE_PRESS_CONTROL", None)
    if policy == "before":
        os.environ["VISIBLE_PRESS_CONTROL"] = "1"
    mode = sys.argv[1]''')
launch = once(launch,'timeout=43','timeout=55')
(out / "run.py").write_text(launch)
shared = (here.parent / "os-guard/main.swift").read_text()
src = (section(shared,"import AppKit","func sourceID") +
       section(shared,"enum Failure","    func focus") +
       section(shared,"    func buttons","    func scan") +
       section(shared,"    func press","    func guardPath"))
src = once(src,'["Synchronize", "Connect"]','[' + labels + ']')
src = once(src,'Thread.sleep(forTimeInterval: seconds)','RunLoop.current.run(until: Date(timeIntervalSinceNow: seconds))')
src = once(src,'log(step, ["begin": start, "status": status.rawValue])', 'log(step, ["begin": start, "status": status.rawValue, "button": button.name])')
src = src.replace("pause(0.55)", "pause(0.36)")
probe = (previous / "probe.swift").read_text()
probe = once(probe, 'func wheel(_ point: CGPoint)', 'func wheel(_ point: CGPoint, _ delta:Int32 = -400)')
probe = once(probe, 'wheel1:-400', 'wheel1:delta')
probe = swap(probe,'        if mode == "ax" {','        if !vo {','ax.swift')
probe = swap(probe,'        _ = try buttons("after-stationary")','    }\n}\n\nvar model','vo.swift')
(out / "main.swift").write_text(src + probe)
for host in ("gpui", "rune"):
    name = host + "-parallel"
    shutil.copy2(out.parent / name, out / name)
with (out / "stage.sha256").open("w") as manifest:
    for path in sorted(out.rglob("*")):
        if path.is_file() and path.name != "stage.sha256":
            line = hashlib.sha256(path.read_bytes()).hexdigest() + "  " + str(path.relative_to(out))
            print(line, file=manifest)
            print(line)
