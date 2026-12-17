"""Guest stage over the frame-delivery observer and AppKit hook."""
from pathlib import Path
import subprocess
import sys

from frames import order, replace


def stage():
    observer = replace(Path("observe.swift").read_text(),
        ("        func patch(_ x: Int, _ y: Int) -> Bool {", """        // One synthetic window. The binary strip is well to the right of the click patch.
        func decode() -> [Int] {
            let cx = width / 2
            for step in [4, 8] {
                for x in [cx + 16 * step + step / 2, cx + 16 * step + step / 2 - 1] {
                    guard x >= 0, x + 23 * step < width else { continue }
                    for y in stride(from: height / 4, to: height * 3 / 4, by: 2) {
                        let start = base.advanced(by: y * pitch + x * 4).assumingMemoryBound(to: UInt8.self)
                        var code = 0
                        for i in 0..<24 {
                            let p = start.advanced(by: i * step * 4)
                            let bit: Int
                            if min(p[0], p[1], p[2]) >= 240 { bit = 1 }
                            else if max(p[0], p[1], p[2]) <= 15 { bit = 0 }
                            else { break }
                            code = (code << 1) | bit
                        }
                        if code >> 16 == 0xd3 && ((code >> 8) & 255) + (code & 255) == 255 {
                            return [code, x, y, step]
                        }
                    }
                }
            }
            return [0, 0, 0, 0]
        }
        trace.metadata += decode()
        func patch(_ x: Int, _ y: Int) -> Bool {"""))
    trial = replace(Path("trial.py").read_text(),
        ("trial(block, arm, delay_ms, hook)", "trial(block, arm, delay_ms, stripe)"),
        ("    row = dict(hook=hook,", "    hook = True\n    row = dict(stripe=stripe, hook=hook,"),
        ('        if arm == "defer":', '''        if stripe:
            env["MF_FIXTURE_STRIPE"] = "1"
            env["DYLD_INSERT_LIBRARIES"] += ":" + str(Path("Submit.dylib").resolve())
        if arm == "defer":'''),
        ('    row["frames"] = [f[:-12] for f in captured]', '    row["frames"] = [f[:-16] for f in captured]'),
        ('    row["samples"] = [f[-12:] for f in captured]', '''    row["samples"] = [f[-16:-7] + f[-3:] for f in captured]
    row["tags"] = [f[-7:-3] for f in captured]'''),
        ('            print(json.dumps(row,', '''            row["metal"] = [[label, int(index), int(at), int(a), int(b)]
                            for label, index, at, a, b in re.findall(
                                r"submit (\\w+) (\\d+) (\\d+) (\\d+) (\\d+)", trace)]
            print(json.dumps(row,'''))
    for file, content in (("strip.swift", observer), ("capture.py", trial)):
        with Path(file).open("x") as output:
            output.write(content)


if __name__ == "__main__":
    if sys.argv[1:] == ["stage"]:
        stage()
    else:
        if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
            raise SystemExit("Dedicated guest required")
        from capture import trial
        for block in map(int, sys.argv[1:]):
            for host, stripe in order(block):
                trial(block, host, 0, stripe)
