"""Apply the same interior marker and vary only explicit mouse moves between down/up pairs."""
import hashlib
from pathlib import Path
import runpy
import shutil
import sys

HERE = Path(__file__).resolve().parent
control = runpy.run_path(str(HERE.parent / "drain-control/stage.py"))
edit = control["edit"]


def stage(root):
    dest = root / "guest"
    control["stage"](dest)
    edit(dest / "gesture.swift", ("stride(from: 12, to: height-12", "stride(from: 140, to: height-12"))
    hashes = {k: v for v,k in (line.split() for line in
              (HERE.parent / "raw/drain-control/guest.sha256").read_text().splitlines())}
    for name in ("run_window.py", "gesture.swift", "stamps.swift", "Receipt.m", "Observe.m",
                 "app/main.luau", "app/providers/searcher/worker.py"):
        if hashlib.sha256((dest / name).read_bytes()).hexdigest() != hashes[name]:
            raise ValueError(name)
    for arm in ("base", "candidate"):
        (dest / f"rune-{arm}-parallel").unlink()
    shutil.copy2(HERE / "run.py", dest / "stream.py")
    edit(dest / "gesture.swift",
         ("    var posts =", '''    let sendMoves = ProcessInfo.processInfo.environment["MF_MOTION"] == "1"
    var posts ='''),
         ("        let destination = Int(point.x)", """        guard sendMoves else { return }
        let destination = Int(point.x)"""))
    edit(dest / "run_window.py",
         ('            row["drain"] =', r'''            row["explicit"] = int(os.environ["MF_MOTION"])
            row["guards"] = [[int(t), int(v), names.split(",") if names else []] for t, v, names in
                             re.findall(r"drain (\d+) guard (\d+) order \[([A-Za-z:,]*)\]", trace)]
            row["ran"] = [[int(t), name] for t, name in re.findall(r"action (\d+) ([A-Za-z]+)", trace)]
            row["drain"] ='''))


if __name__ == "__main__":
    stage(Path(sys.argv[1]))
