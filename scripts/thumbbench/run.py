#!/usr/bin/env python3
"""Build and run the thumbnail engine benchmark. See README.md.

    python3 scripts/thumbbench/run.py compare [--count 2000] [thumbbench args...]
    python3 scripts/thumbbench/run.py live|replay [args...]
"""
import os, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
FIX = os.path.join(ROOT, "target", "thumbbench", "fixture")
OUT = os.path.join(ROOT, "target", "thumbbench")


def main():
    args = sys.argv[1:] or ["compare"]
    cmd, rest = args[0], args[1:]
    count = 2000
    if "--count" in rest:
        i = rest.index("--count"); count = int(rest[i + 1]); del rest[i:i + 2]
    if cmd in ("compare", "live") and "--fixture" not in rest:
        have = len([f for f in os.listdir(FIX) if f.endswith(".jpg")]) if os.path.isdir(FIX) else 0
        if have != count:  # fixture creation stays outside every timed section
            subprocess.run([sys.executable, "-B", os.path.join(ROOT, "scripts/thumbbench/fixture.py"),
                            "--out", FIX, "--count", str(count)], check=True)
        rest += ["--fixture", FIX]
    if "--out" not in rest and cmd != "live":
        rest += ["--out", OUT]
    subprocess.run(["cargo", "build", "--locked", "--quiet", "--release", "-p", "moonframe-fs", "--example", "thumbbench"], cwd=ROOT, check=True)
    sys.exit(subprocess.run([os.path.join(ROOT, "target/release/examples/thumbbench"), cmd, *rest], cwd=ROOT).returncode)


if __name__ == "__main__":
    main()
