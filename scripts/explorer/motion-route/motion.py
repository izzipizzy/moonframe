"""Run only on a dedicated guest in a fresh copy of the frame-delivery stage."""
from contextlib import redirect_stdout
import hashlib
from io import StringIO
import json
from pathlib import Path
import subprocess
import sys


def order(block):
    # Four balanced orders followed by their reverses.
    cells = (("gpui", "default"), ("rune", "none"), ("gpui", "none"), ("rune", "default"))
    if block == -1:
        return cells
    if block not in range(8):
        raise ValueError("invalid block")
    sequence = [cells[(block + i) % 4] for i in (0, 1, 3, 2)]
    return sequence if block < 4 else sequence[::-1]


def fixture(source, mode):
    token = b'background = "#00ff00"'
    if source.count(token) != 1 or mode not in ("default", "none"):
        raise ValueError("invalid click fixture")
    if mode == "default":
        return source
    return source.replace(token, token + b', transition = "none"')


def run(blocks):
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("requires an isolated macOS guest")
    from trial import trial

    path = Path("app/main.luau")
    source = path.read_bytes()
    if source != Path("control.luau").read_bytes():
        raise ValueError("unexpected starting file")
    try:
        for block in blocks:
            for host, mode in order(block):
                path.write_bytes(fixture(source, mode))
                sha = hashlib.sha256(path.read_bytes()).hexdigest()
                buf = StringIO()
                try:
                    with redirect_stdout(buf):
                        trial(block, host + "-parallel", 0, False)
                finally:
                    row = json.loads(buf.getvalue()) if buf.tell() else {"failure": "no trace"}
                    row.update(style=mode, fixture=sha)
                    print(json.dumps(row, separators=(",", ":")), flush=True)
    finally:
        path.write_bytes(source)


if __name__ == "__main__":
    run(map(int, sys.argv[1:]))
