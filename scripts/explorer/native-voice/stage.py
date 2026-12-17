"""Only a synthetic shell and a restricted process sink go into the guest."""
from pathlib import Path
import sys, shutil, hashlib

here = Path(__file__).resolve().parent
out = Path(sys.argv[1])
gate = out / "app/providers/gate"
gate.mkdir(parents=True)
(gate / "provider.toml").write_text('kind = "process"\ncommand = ["python3", "-B", "worker.py"]\nstart = "always"\n')
(gate / "worker.py").write_text('''import json,os,sys,time
with open(os.environ["NATIVE_EVENTS"], "x") as sink:
    for line in sys.stdin:
        name = json.loads(line)["message"]
        if name in ("Target", "Neighbor", "First", "Second", "Third", "Fourth"):
            print(json.dumps([time.time_ns() // 1000, name]), file=sink, flush=True)
''')
shutil.copyfile(here / "main.luau", out / "app/main.luau")
shutil.copyfile(here / "run.py", out / "run.py")
shared = (here.parent / "os-guard/main.swift").read_text()
def section(start, end):
    i = shared.index(start)
    return shared[i:shared.index(end, i)]
src = (section("import AppKit", "func sourceID") +
       section("enum Failure", "    func focus") +
       section("    func buttons", "    func scan") +
       section("    func press", "    func guardPath"))
src = src.replace('["Synchronize", "Connect"]', '["Target", "Neighbor", "First", "Second", "Third", "Fourth"]')
src = src.replace('Thread.sleep(forTimeInterval: seconds)', 'RunLoop.current.run(until: Date(timeIntervalSinceNow: seconds))')
src = src.replace('log(step, ["begin": start, "status": status.rawValue])', 'log(step, ["begin": start, "status": status.rawValue, "button": button.name])')
(out / "main.swift").write_text(src + (here / "probe.swift").read_text())
for host in ("gpui", "rune"):
    name = host + "-parallel"
    shutil.copy2(out.parent / name, out / name)
for path in sorted(out.rglob("*")):
    if path.is_file():
        print(hashlib.sha256(path.read_bytes()).hexdigest(), "", path.relative_to(out))
