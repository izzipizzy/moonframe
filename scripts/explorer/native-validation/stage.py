"""Extend the immutable os-guard guest payload, with no host UI or input."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys

here = Path(__file__).resolve().parent
out = Path(sys.argv[1])
subprocess.run([sys.executable, "-B", str(here.parent / "os-guard/stage.py"), str(out)],
               check=True, stdout=subprocess.DEVNULL)
shutil.copy(here / "Return.m", out)
shutil.copy(here / "guest.sh", out)
shutil.copytree("target/memory16/toolbox", out / "toolbox")

def edit(name, old, new):
    path = out / name
    src = path.read_text()
    assert src.count(old) == 1
    path.write_text(src.replace(old, new))

# Keep 20.5 and 121 as physical pointer controls. Inspect the two additional points via AX only.
edit("main.swift", "    func guardPath() throws {", """
    func edge(_ button: Button, _ x: CGFloat, _ step: String) throws {
        let point = CGPoint(x: button.frame.minX + x, y: button.frame.midY)
        try check(point)
        var hit: AXUIElement?
        let status = AXUIElementCopyElementAtPosition(app, Float(point.x), Float(point.y), &hit)
        var row: Row = ["status": status.rawValue, "x": x]
        var roles = [String]()
        var belongs = false
        for _ in 0..<12 {
            guard let node = hit else { break }
            roles.append((attr(node, kAXRoleAttribute) as? String) ?? "?")
            if CFEqual(node, button.node) { belongs = true; break }
            guard let parent = attr(node, kAXParentAttribute),
                  CFGetTypeID(parent) == AXUIElementGetTypeID() else { break }
            hit = (parent as! AXUIElement)
        }
        row["roles"] = roles
        row["belongs"] = belongs
        log(step, row)
    }

    func guardPath() throws {""")
edit("main.swift", "            try press(list[1],", """            try edge(list[1], 81, state + "-81")
            try edge(list[1], 83, state + "-83")
            try press(list[1],""")
edit("run.py", "time.sleep(2)", "time.sleep(4)")
edit("run.py", "        with subprocess.Popen([binary,", """        trace = Path(tmp) / "trace"
        if mode != "guard" and not os.getenv("PLAIN"):
            env["MF_SYNTHETIC_RETURN"] = "1"
            env["DYLD_INSERT_LIBRARIES"] = str(Path("Return.dylib").resolve())
            record["hook"] = digest("Return.dylib")
        with trace.open("wb") as err, subprocess.Popen([binary,""")
edit("run.py", "env=env) as app:", "env=env, stderr=err) as app:")
edit("run.py", "                print(json.dumps(record,", """                lines = trace.read_text(errors="replace").splitlines()
                record["native"] = [s.split(" ", 3)[1:] for s in lines if s.startswith("MF_NATIVE ")]
                record["warnings"] = dict(imk=sum("IMKCFRunLoop" in s for s in lines),
                                          icu=sum("ICU4X data error" in s for s in lines),
                                          other=sum(not s.startswith("MF_NATIVE ") for s in lines))
                print(json.dumps(record,""")
edit("run.py", 'binary = "./" + host + "-parallel"',
     'binary = "./" + host + ("-original" if os.getenv("ORIGINAL") else "-parallel")')
for engine in ("gpui", "rune"):
    shutil.copy(Path("target/memory16") / (engine + "-parallel"), out / (engine + "-original"))
for path in sorted(out.rglob("*")):
    if path.is_file():
        print(hashlib.sha256(path.read_bytes()).hexdigest(), " " + str(path.relative_to(out)))
