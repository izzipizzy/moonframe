"""Rotate three fill policies. Each process supplies a single paired observation."""
from contextlib import redirect_stdout
import hashlib
from io import StringIO
import json
from pathlib import Path
import subprocess
import sys

STYLES = ("instant", "default", "fade")


def policies(block):
    if block not in range(-1, 6):
        raise ValueError("invalid block")
    if block == -1:
        return STYLES
    start = block % 3
    order = STYLES[start:] + STYLES[:start]
    return order if block < 3 else order[::-1]


def fixture(source, block):
    old = json.dumps(STYLES)[1:-1].encode()
    if source.count(old) != 1:
        raise ValueError("invalid template")
    return source.replace(old, json.dumps(policies(block))[1:-1].encode())


def hosts(block):
    order = ("gpui", "rune")
    return order if block % 2 == 0 else order[::-1]


def run(blocks):
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("dedicated guest required")
    from trial import trial

    path = Path("app/main.luau")
    original = Path("template.luau").read_bytes()
    if path.read_bytes() != original:
        raise ValueError("unexpected guest input")
    try:
        for block in blocks:
            path.write_bytes(fixture(original, block))
            for host in hosts(block):
                output = StringIO()
                try:
                    with redirect_stdout(output):
                        trial(block, host + "-parallel", 0, False)
                finally:
                    row = json.loads(output.getvalue()) if output.tell() else {"failure": "no output"}
                    row.update(policies=policies(block), fixture=hashlib.sha256(path.read_bytes()).hexdigest())
                    print(json.dumps(row, separators=(",", ":")), flush=True)
    finally:
        path.write_bytes(original)


if __name__ == "__main__":
    run(map(int, sys.argv[1:]))
