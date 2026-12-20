"""Build the private stream probe from the byte-checked single-action stage."""
import argparse
from pathlib import Path
import runpy
import shutil

HERE = Path(__file__).resolve().parent
LANES = runpy.run_path(str(HERE / "run.py"))["LANES"]


def edit(path, *edits):
    code = path.read_text()
    for old, new in edits:
        if code.count(old) != 1:
            raise ValueError((path, old))
        code = code.replace(old, new)
    path.write_text(code)


def stage(dest):
    previous = runpy.run_path(str(HERE.parent / "drain-async/stage.py"))
    previous["main"].__globals__["DEST"] = dest
    previous["main"]()
    shutil.copyfile(HERE / "main.luau", dest / "app/main.luau")
    shutil.copyfile(HERE / "run.py", dest / "stream.py")
    edit(dest / "app/providers/searcher/worker.py",
         ("range(81920)", "range(327680)"),
         ("    for line in sys.stdin:", '    lanes = ""\n    for line in sys.stdin:'),
         ("        result = dict(ticket=", '''        lanes += chr(64 + request["message"]["lane"])
        result = dict(lanes=lanes, ticket='''))
    edit(dest / "Receipt.m",
         ("NSInteger number;", "NSInteger number, source;"),
         ("    seen[layer][up]++;", """    p->source = CGEventGetIntegerValueField(event.CGEvent, kCGEventSourceUserData);
    seen[layer][up]++;"""),
         (r'%lld %lld\n",', r'%lld %lld %ld\n",'),
         ("s.bracket, s.out);", "s.bracket, s.out, (long)s.source);"))
    edit(dest / "gesture.swift",
         ("    var serial = 0", """    var posts = [[Int]]()
    var serial = 0"""),
         ("func click(_ pid: Int32, setupOffset: CGFloat? = nil)", "func click(_ pid: Int32, lane: Int)"),
         ("x: $0.x, y: $0.y + (setupOffset ?? 0)", "x: $0.x + (CGFloat(lane) - 8.5) * 28, y: $0.y"),
         ("guard posted == nil, let point,", "guard let point,"),
         ("""        if setupOffset != nil {
            down.post(tap: .cghidEventTap)
            up.post(tap: .cghidEventTap)
            emit("setup")
            return
        }
        trace.arm()
        #endif
        green.toggle()
        posted = Int64(CACurrentMediaTime() * 1e6)""", """        down.setIntegerValueField(.eventSourceUserData, value: Int64(lane))
        up.setIntegerValueField(.eventSourceUserData, value: Int64(lane))
        let begin = Int(CACurrentMediaTime() * 1e6)
        if posted == nil {
            trace.arm()
            green = true
            posted = Int64(begin)
        }
        #endif"""),
         ("        #if PICK\n        emit", """        posts.append([lane, Int(point.x), begin, trace.afterDown, trace.afterUp])
        if posts.count == 16 { trace.last = trace.afterUp }
        #if PICK
        emit"""),
         ("                self.posted = nil", """                ticker?.cancel()
                self.posted = nil"""),
         ("                await MainActor.run { probe.click(pid) }", """                for (i, lane) in LANES.enumerated() {
                    if i > 0 {
                        try? await Task.sleep(nanoseconds: i == 8 ? 1_150_000_000 : 19_000_000)
                    }
                    await MainActor.run { probe.click(pid, lane: lane) }
                }
                await MainActor.run {
                    probe.trace.posts = probe.posts
                }""".replace("LANES", str(LANES))))
    edit(dest / "stamps.swift",
         ("    var afterDown", "    var posts = [[Int]]()\n    var last = 0\n    var afterDown"),
         ("guard let reached, display - reached >= 650_000, target else", "guard last > 0, metadata[7] - last >= 1_500_000 else"),
         ("withJSONObject: samples", "withJSONObject: [posts, samples]"))
    edit(dest / "run_window.py",
         ("    captured = json.loads(frames)", """    row["posts"], captured = json.loads(frames)
    row["capture_end"] = anchor()
    time.sleep(0.25)
    row["idle"] = anchor()
    time.sleep(1.0)"""))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("destination", type=Path)
    stage(parser.parse_args().destination)
