"""Rebuild the prior release observer and extend its sampling to three rows."""
import argparse
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent
KIT = HERE.parent


def change(path, before, after):
    source = path.read_text()
    if source.count(before) != 1:
        raise ValueError(before)
    path.write_text(source.replace(before, after))


def stage(path, binaries=None):
    args = ["--binaries", binaries] if binaries else []
    subprocess.run([sys.executable, "-B", KIT / "frame-delivery/stage.py", path, *args], check=True)
    subprocess.run([sys.executable, "-B", "frames.py", "stage"], cwd=path, check=True)
    for name in ("template.luau", "app/main.luau"):
        shutil.copyfile(HERE / "main.luau", path / name)
    shutil.copyfile(HERE / "run_rows.py", path / "run_rows.py")
    shutil.copyfile(KIT / "raw/motion-route/toolbox.sha256", path / "toolbox.sha256")

    # Reuse the original 85-point grid, including exact extrema and counts.
    # Pack three rows followed by the single stamp from this locked buffer.
    observer = path / "observe.swift"
    change(observer, "if patch(x, y) && y + 16 < height && patch(x, y + 8) {",
           """if y + 144 < height && [0, 64, 128].allSatisfy({
                patch(x, y + $0) && patch(x, y + $0 + 8)
            }) {""")
    stamps = path / "stamps.swift"
    change(stamps, "private var reference = [SIMD3<Int>]()",
           "private var reference = [[SIMD3<Int>]]()")
    change(stamps, "reference.count == 85", "reference.count == 3")
    change(stamps, "display - reached >= 650_000", "display - reached >= 1_050_000")
    code = stamps.read_text()
    loop = code[code.index("        var pixels ="):code.index("        row += metadata")]
    grid = loop[:loop.index("        guard let posted")]
    grid = grid.replace("Int(point.y) + dy", "Int(point.y) + index * 64 + dy")
    delta = loop[loop.index("        var changed ="):]
    delta = delta.replace("zip(reference, pixels)", "zip(reference[index], pixels)")
    def indent(s):
        return "".join("    " + line for line in s.splitlines(keepends=True))
    change(stamps, loop, """        var packed = [Int]()
        if posted == nil { reference.removeAll(keepingCapacity: true) }
        for index in 0..<3 {
""" + indent(grid) + """            if posted == nil {
                reference.append(pixels)
                row.append(0)
                row.append(0)
            } else {
""" + indent(indent(delta)) + """            }
            packed.append(contentsOf: row)
        }
        var row = packed
        guard let posted else {
            baseline = target ? row + metadata + [Int(CACurrentMediaTime() * 1e6), 0, 0] : []
            return false
        }
""")
    change(path / "trial.py", '    row["frames"] = [f[:-12] for f in captured]',
           '    row["rows"] = [f[:-12] for f in captured]')
    files = [p for p in path.rglob("*") if p.is_file() and "toolbox" not in p.relative_to(path).parts]
    with (path / "stage.sha256").open("x") as out:
        for f in sorted(files):
            print(hashlib.sha256(f.read_bytes()).hexdigest(), " " + str(f.relative_to(path)), file=out)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--binaries", type=Path)
    args = parser.parse_args()
    stage(args.destination, args.binaries)
