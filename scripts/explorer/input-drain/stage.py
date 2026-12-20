"""Make a new private Rune workspace from the pinned local checkout."""
import argparse
from pathlib import Path
import runpy
import shutil
import subprocess

HERE = Path(__file__).resolve().parent
PIN = "a8ca769b944598e179f33cc6843629b90e6ca831"


def stage(source, work, candidate):
    revision = subprocess.check_output(
        ["git", "-C", source, "rev-parse", "HEAD"], text=True
    ).strip()
    if revision != PIN or source in work.parents:
        raise ValueError("expected the pinned checkout and a separate destination")
    subprocess.run(["git", "-C", source, "diff", "--quiet", "HEAD", "--",
                    "Cargo.lock", "Cargo.toml", "crates"], check=True)
    work.mkdir(parents=True)
    for name in ("Cargo.toml", "Cargo.lock"):
        shutil.copy2(source / name, work / name)
    for name in ("crates", "examples", "demo", "themes", "www/app"):
        shutil.copytree(source / name, work / name)
    (work / ".drain-copy").touch()
    runpy.run_path(str(HERE / "focus.py"))["focus"](work)
    if candidate:
        with (HERE / "rune.patch").open("rb") as patch:
            subprocess.run(["patch", "-p1"], cwd=work, stdin=patch, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("work", type=Path)
    parser.add_argument("--candidate", action="store_true")
    args = parser.parse_args()
    stage(args.source.resolve(), args.work.resolve(), args.candidate)
