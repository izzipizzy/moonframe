"""Add deadline-controlled service and tagged cross-target motion to the sealed stream probe."""
from pathlib import Path
import runpy
import shutil
import sys

HERE = Path(__file__).resolve().parent
stream = runpy.run_path(str(HERE.parent / "drain-stream/stage.py"))
edit = stream["edit"]


def stage(dest):
    stream["stage"](dest)
    shutil.copyfile(HERE / "run.py", dest / "stream.py")
    edit(dest / "app/providers/searcher/worker.py",
         ("Rank synthetic issue titles on demand.", "Serve previously ranked results after a timed wait."),
         ('    ready = dict(ticket=ticket, phase="ready")', '''    service = int(os.environ["MF_SERVICE_MS"])
    answers = {key: sorted((-score, i) for title, score, i in issues if key in title)
               for key in categories}
    ready = dict(ticket=ticket, phase="ready")'''),
         ("        hits = sorted((-score, i) for title, score, i in issues if query in title)", """        deadline = start + service * 1000
        while (remaining := deadline - now()) > 0:
            time.sleep(remaining / 1000000)
        hits = answers[query]"""),
         ("dict(received=received,", "dict(deadline=deadline, received=received,"))
    edit(dest / "Receipt.m",
         ("    if (type != NSEventTypeLeftMouseDown", r'''    if (type == NSEventTypeMouseMoved) {
        long long begin = now();
        long long tag = CGEventGetIntegerValueField(event.CGEvent, kCGEventSourceUserData);
        original(target, selector, event);
        if (tag >= 101 && tag <= 160) {
            fprintf(stderr, "mf_move %d %lld %lld %lld\n", layer, tag, begin, now());
        }
        return;
    }
    if (type != NSEventTypeLeftMouseDown'''))
    edit(dest / "gesture.swift",
         ("    func click(_ pid:", """    func move(_ pid: Int32, to lane: Int, part: Int) {
        guard let point, let previous = posts.last,
              NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { exit(8) }
        let destination = Int(point.x) + 28 * lane - 238
        let x = previous[1] + (destination - previous[1]) * part / 4
        let position = CGPoint(x: CGFloat(x), y: point.y)
        guard let event = CGEvent(mouseEventSource: nil, mouseType: .mouseMoved,
                                  mouseCursorPosition: position, mouseButton: .left) else { exit(9) }
        let tag = 101 + trace.moves.count
        event.setIntegerValueField(.eventSourceUserData, value: Int64(tag))
        let start = Int(CACurrentMediaTime() * 1e6)
        event.post(tap: .cghidEventTap)
        trace.moves.append([tag, x, start, Int(CACurrentMediaTime() * 1e6)])
    }

    func click(_ pid:"""),
         ("                        try? await Task.sleep(nanoseconds: i == 8 ? 1_150_000_000 : 19_000_000)",
          """                        if i == 8 { try? await Task.sleep(nanoseconds: 1_131_000_000) }
                        for part in 1...4 {
                            try? await Task.sleep(nanoseconds: 3_800_000)
                            await MainActor.run { probe.move(pid, to: lane, part: part) }
                        }
                        try? await Task.sleep(nanoseconds: 3_800_000)"""))
    edit(dest / "stamps.swift",
         ("    var posts =", "    var moves = [[Int]]()\n    var posts ="),
         ("[posts, samples]", "[posts, moves, samples]"))
    edit(dest / "run_window.py",
         ('row["posts"], captured', 'row["posts"], row["moves"], captured'),
         ('            row["drain"] =', '''            row["service_ms"] = int(os.environ["MF_SERVICE_MS"])
            row["motion"] = [list(map(int, line.split()[1:])) for line in trace.splitlines()
                             if line.startswith("mf_move ")]
            row["drain"] ='''))


if __name__ == "__main__":
    stage(Path(sys.argv[1]))
