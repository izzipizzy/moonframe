"""Prepare the fixed open-loop observer in a fresh private directory."""
from pathlib import Path
import hashlib
import runpy
import shutil
import sys

HERE = Path(__file__).resolve().parent
control = runpy.run_path(str(HERE.parent / "drain-control/stage.py"))
driver = runpy.run_path(str(HERE / "run.py"))
edit = control["edit"]


def stage(dest):
    control["stage"](dest)
    swift = dest / "gesture.swift"
    edit(swift, ("stride(from: 12, to: height-12", "stride(from: 140, to: height-12"))
    for line in (HERE.parent / "raw/drain-control/guest.sha256").read_text().splitlines():
        digest, name = line.split()
        if name in ("rune-base-parallel", "rune-candidate-parallel", "gesture.swift", "stamps.swift",
                    "app/main.luau", "app/providers/searcher/worker.py", "run_window.py", "Receipt.m"):
            if hashlib.sha256((dest / name).read_bytes()).hexdigest() != digest:
                raise ValueError(name)
    shutil.copyfile(HERE / "run.py", dest / "stream.py")
    source = swift.read_text()
    move = source[source.index("    func move("):source.index("    func click(")]
    loop = source[source.index("                for (i, lane)"):source.index("                    probe.trace.posts")]
    targets = list(zip(driver["LANES"], driver["OFFSETS"]))
    edit(swift, (move, ""),
         ("        let begin = Int(CACurrentMediaTime() * 1e6)\n        if posted == nil {", "        if posted == nil {"),
         ("            posted = Int64(begin)\n        }", """        }
        let begin = Int(CACurrentMediaTime() * 1e6)
        if posted == nil { posted = Int64(begin) }"""),
         (loop, """                let epoch = Int(CACurrentMediaTime() * 1e6)
                let targets = TARGETS
                for (lane, offset) in targets {
                    let due = epoch + offset
                    while true {
                        let left = due - Int(CACurrentMediaTime() * 1e6)
                        if left <= 0 { break }
                        try? await Task.sleep(nanoseconds: UInt64(left) * 1000)
                    }
                    await MainActor.run { probe.click(pid, lane: lane) }
                }
                await MainActor.run {
                    probe.trace.epoch = epoch
                    probe.trace.due = targets.map { epoch + $0.1 }
""".replace("TARGETS", str(targets))))
    edit(dest / "stamps.swift",
         ("    var moves = [[Int]]()", "    var epoch = 0\n    var due = [Int]()"),
         ("[posts, moves, samples]", "[posts, epoch, due, samples] as [Any]"))
    edit(dest / "run_window.py",
         ('row["posts"], row["moves"], captured', 'row["posts"], row["epoch"], row["due"], captured'))


if __name__ == "__main__":
    stage(Path(sys.argv[1]))
