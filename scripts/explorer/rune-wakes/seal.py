"""Freeze sanitized artifacts from one private recording."""
from pathlib import Path
import difflib
import ast
import gzip
import json
import hashlib
import re
import shutil
import sys

HERE = Path(__file__).resolve().parent
BASE = HERE.parent
RAW = BASE / "raw/rune-wakes"
work = Path(sys.argv[1]).resolve()
pin = Path.home()/".cargo/git/checkouts/rune-c9b805e9ed8a3730/a8ca769/crates/rune/src"
modified = work/"upstream/crates/rune/src"
app = work/"project/crates/moonframe-rune/src"
# The shared worktree can change during a guest session. Recover the staged
# sources by undoing the checked literal substitutions on private copies.
moon = work/"original"
moon.mkdir(exist_ok=True)
edits = [tuple(map(ast.literal_eval, node.value.args))
         for node in ast.parse((HERE/"candidate.py").read_text()).body
         if isinstance(node, ast.Expr) and isinstance(node.value, ast.Call)]
saved = {}
for name in ("lib.rs","windows.rs"):
    text = (app/name).read_text()
    for path,old,new in reversed(edits):
        if path == name:
            if text.count(new) != 1:
                raise ValueError(name)
            text = text.replace(new, old)
    saved[name] = text
    (moon/name).write_text(text)
(RAW/"original.json.gz").write_bytes(gzip.compress(json.dumps(saved).encode(), mtime=0))
for f in sorted(work.iterdir()):
    if f.suffix not in (".log", ".jsonl", ".sha256"):
        continue
    target = RAW / f.name
    if target.exists():
        continue
    if f.suffix != ".log":
        shutil.copyfile(f, target)
        continue
    text = f.read_text().replace(str(work), "<work>").replace(str(work).removeprefix("/private"), "<work>")
    text = text.replace(str(BASE.parents[1]), "<repo>").replace(str(Path.home()), "<home>")
    target.write_text(re.sub(r"/tmp/mfdrain\.\w+", "<guest>", text))

sources = []
for name, a, b, paths in [
    ("rune", pin, modified, ["lib.rs", "runtime/input/action.rs", "runtime/commit/watch.rs",
                            "runtime/frame.rs", "window/create.rs", "window/win.rs", "window/events.rs",
                            "window/lifecycle.rs", "window/presented.rs", "window/draw.rs"]),
    ("moonframe", moon, app, ["windows.rs", "lib.rs"])]:
    patch = []
    for p in paths:
        for label, folder in (("before", a), ("after", b)):
            sources.append((f"{name}/{label}/{p}", folder/p))
        patch.extend(difflib.unified_diff((a/p).read_text().splitlines(True),
                                        (b/p).read_text().splitlines(True), "a/"+p, "b/"+p))
    (RAW/(name+".patch")).write_text("".join(patch))

for path in ("Cargo.lock", "crates/moonframe-core/src/module.rs", "crates/moonframe-core/src/read/fields.rs",
             "crates/moonframe-app/examples/window_agent.rs", "crates/moonframe-rune/src/style.rs"):
    sources.append((path, work/"project"/path))
(RAW/"inputs.sha256").write_text("".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {name}\n"
                                      for name,p in sources))

