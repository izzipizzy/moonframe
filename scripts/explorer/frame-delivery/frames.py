"""Stage in a fresh guest directory alongside the pinned event-delivery inputs."""
from pathlib import Path
import subprocess
import sys


def replace(text, *changes):
    for a, b in changes:
        if text.count(a) != 1:
            raise ValueError(a)
        text = text.replace(a, b)
    return text


def stage():
    from delivery import staged

    observer = replace(Path("first.swift").read_text(),
        ("    var ready = false", "    var serial = 0\n    var ready = false"),
        ("of type: SCStreamOutputType) {", """of type: SCStreamOutputType) {
        let entered = Int(CACurrentMediaTime() * 1e6)
        serial += 1"""),
        ("        let pitch = CVPixelBufferGetBytesPerRow(image)", """        let pts = sample.presentationTimeStamp
        trace.metadata = [serial, Int(tick), Int(timebase.numer), Int(timebase.denom),
                          Int(pts.value), Int(pts.timescale), Int(pts.epoch), entered,
                          Int(CACurrentMediaTime() * 1e6)]
        let pitch = CVPixelBufferGetBytesPerRow(image)"""),
        ("        up.post(tap: .cghidEventTap)\n        #if PICK",
         """        trace.afterDown = Int(CACurrentMediaTime() * 1e6)
        up.post(tap: .cghidEventTap)
        trace.afterUp = Int(CACurrentMediaTime() * 1e6)
        #if PICK"""))
    trace = replace(Path("trace.swift").read_text(),
        ("import Foundation", "import Foundation\nimport QuartzCore"),
        ("final class PixelTrace {", """final class PixelTrace {
    var metadata = [Int]()
    var afterDown = 0
    var afterUp = 0"""),
        ("baseline = target ? row : []", "baseline = target ? row + metadata + [Int(CACurrentMediaTime() * 1e6), 0, 0] : []"),
        ("samples.append(row)", """row += metadata + [Int(CACurrentMediaTime() * 1e6), afterDown, afterUp]
        samples.append(row)"""))
    driver = replace(staged(Path("run.py").read_text()),
        ('    row["frames"] = json.loads(frames)', '''    captured = json.loads(frames)
    row["frames"] = [f[:-12] for f in captured]
    row["samples"] = [f[-12:] for f in captured]'''))
    for name, text in (("observe.swift", observer), ("stamps.swift", trace), ("trial.py", driver)):
        with Path(name).open("x") as f:
            f.write(text)


def order(block):
    cells = [("rune-parallel", True), ("gpui-parallel", True),
             ("rune-parallel", False), ("gpui-parallel", False)]
    if block == -1:
        return cells[:2]
    # Four balanced rows then one reversed pair of rows.
    return [cells[(block + i) % 4] for i in (0, 1, -1, 2)] if block < 4 else cells[::1 if block == 4 else -1]


if __name__ == "__main__":
    if sys.argv[1:] == ["stage"]:
        stage()
    else:
        if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
            raise SystemExit("Dedicated guest required")
        from trial import trial
        for i in map(int, sys.argv[1:]):
            for host, hook in order(i):
                trial(i, host, 0, hook)
