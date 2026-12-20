"""Capture real Rune Studio prefixes or verify the saved traces and PNGs."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

here = Path(__file__).resolve().parent
script = here / "unified.json"
evidence = here.parents[2] / "scripts/explorer"
events = json.loads(script.read_text())
marks = {e["name"]: e["t"] for e in events if e.get("type") == "mark"}
marks["ordinary"] = marks["picked"]


def ordinary():
    # The sole difference between the two runs is omitting Inspect row.
    arm, = [e for e in events if marks["open"] < e["t"] < marks["armed"]]
    assert (arm["x"], arm["y"]) == (1080, 30)
    return json.dumps([e for e in events if e != arm]).encode()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def observe(root, sources):
    # Only the disposable project under this particular child's TMPDIR.
    for path in root.glob("*/components/message-line.luau"):
        try:
            data = path.read_bytes()
        except FileNotFoundError:
            continue
        if not data:
            continue
        item = {
            "sha256": digest(data),
            "hide": b'feature = "detail"' in data and b"if not wide.shown then return" in data,
            "stack": b'feature = "inline_detail"' in data and b"return ui.column" in data,
        }
        if not sources or sources[-1] != item:
            sources.append(item)


def capture(binary, out, name):
    frame = out / f"{name}.png"
    replay = script
    if name == "ordinary":
        replay = out / "ordinary.json"
        replay.write_bytes(ordinary())
    cmd = [binary, "--no-user", "--snap", frame, "--size", "1280x840",
           "--scale", "1", "--script", replay, "--at", str(marks[name])]
    sources = []
    with tempfile.TemporaryDirectory() as temp, tempfile.TemporaryFile() as log:
        env = dict(os.environ, TMPDIR=temp, MOONFRAME_CAPTURE_DELAY="100", RUST_LOG="warn")
        env.pop("MOONFRAME_STUDIO_MODEL", None)
        with subprocess.Popen(cmd, env=env, stdout=log, stderr=subprocess.STDOUT) as child:
            while child.poll() is None:
                observe(Path(temp), sources)
                time.sleep(0.01)
        log.seek(0)
        # Keep Rune frame and debug warnings only. App logs can contain private paths.
        stats = [s for s in log.read().decode(errors="replace").splitlines() if s.startswith("rune:")]
        record = {"name": name, "at": marks[name], "code": child.returncode,
                  "sources": sources, "stats": stats, "script": digest(replay.read_bytes()),
                  "png": digest(frame.read_bytes()) if frame.exists() else None}
        with (out / "runs.jsonl").open("a") as stream:
            print(json.dumps(record), file=stream)
        print(name, record["code"], ["hide" if s["hide"] else "stack" if s["stack"] else "?" for s in sources],
              stats[-2:-1], flush=True)
        if child.returncode or not record["png"]:
            raise SystemExit(f"{name} failed to capture")


def readback(out):
    frames = sorted(out.glob("*.png"))
    with tempfile.TemporaryDirectory() as temp:
        tool = Path(temp) / "readback"
        subprocess.run(["swiftc", here / "verify.swift", "-o", tool], check=True)
        with (out / "ocr.jsonl").open("x") as stream:
            subprocess.run([tool, *frames], check=True, stdout=stream)


def main():
    if not __debug__:
        raise SystemExit("run without -O to enable checks")
    parser = argparse.ArgumentParser(description=__doc__)
    steps = parser.add_subparsers(dest="task", required=True)
    runner = steps.add_parser("capture")
    runner.add_argument("binary", type=Path)
    runner.add_argument("out", type=Path)
    runner.add_argument("names", nargs="*")
    steps.add_parser("read").add_argument("out", type=Path)
    steps.add_parser("check").add_argument("out", type=Path, nargs="?")
    args = parser.parse_args()
    if args.task == "capture":
        args.out.mkdir()
        (args.out / "unified.json").write_bytes(script.read_bytes())
        for name in args.names or marks:
            capture(args.binary.resolve(), args.out, name)
    elif args.task == "read":
        readback(args.out)
    else:
        raw = args.out or evidence / "raw/unified-native"
        assert (raw / "unified.json").read_bytes() == script.read_bytes()
        cmd = [sys.executable, "-B", evidence / "unified-native/replay.py"]
        if args.out:
            cmd.append(args.out)
        subprocess.run(cmd, check=True)


if __name__ == "__main__":
    main()
