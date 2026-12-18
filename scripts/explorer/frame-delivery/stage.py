"""Reproduce the private guest stage. Source-only mode runs on any replay host."""
import argparse
import hashlib
from pathlib import Path
import shutil

from frames import replace

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent


def prepare(destination, binaries=None):
    destination.mkdir()
    inputs = {
        "run.py": "launch-memory/run.py",
        "delivery.py": "event-delivery/delivery.py",
        "Receipt.m": "event-delivery/Receipt.m",
        "dispatch.py": "startup-dispatch/dispatch.py",
        "measure.py": "presentation/measure.py",
        "run_native.py": "native-acceptance/run_native.py",
        "app/main.luau": "startup-phases/click.luau",
        "frames.py": "frame-delivery/frames.py",
    }
    for name, path in inputs.items():
        (destination / name).parent.mkdir(exist_ok=True)
        shutil.copyfile(ROOT / path, destination / name)

    # Recreate the two stages in startup-phases/stage.sh and first-click/stage.sh.
    marker = replace((ROOT / "presentation/marker.swift").read_text(),
        ("                    try? await Task.sleep(nanoseconds: 300_000_000)\n", ""),
        ("                point = CGPoint(x: x, y: y + 8)",
         """                point = CGPoint(x: x, y: y + 8)
                _ = trace.record(base, pitch: pitch, point: CGPoint(x: x, y: y + 8),
                                 green: false, posted: nil, display: us, target: true)"""))
    trace = replace((ROOT / "presentation/trace.swift").read_text(),
                    ("display - reached >= 250_000", "display - reached >= 650_000"))
    (destination / "first.swift").write_bytes(marker.encode())
    (destination / "trace.swift").write_bytes(trace.encode())
    if binaries:
        for name in ("gpui-parallel", "rune-parallel"):
            shutil.copy(binaries / name, destination / name)
        shutil.copytree(binaries / "toolbox", destination / "toolbox")

    hashes = (ROOT / "raw/frame-delivery/guest.sha256").read_text().splitlines()
    for digest, name in (line.split() for line in hashes):
        file = destination / name
        if file.is_file() and hashlib.sha256(file.read_bytes()).hexdigest() != digest:
            raise ValueError("Different staged input: " + name)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--binaries", type=Path, help="pinned target/memory16 directory")
    args = parser.parse_args()
    prepare(args.destination, args.binaries)
