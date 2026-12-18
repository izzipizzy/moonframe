"""Compare the shipped Cairn palette before and after one explicit reload."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
MOD = Path("mods/palette/main.luau")
SAVED = HERE.parent / "raw/mounted-review/sources.json.gz"


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def capture(binary, out):
    previous = json.loads(gzip.decompress(SAVED.read_bytes()))["examples/cairn/" + str(MOD)]
    out.mkdir()
    with TemporaryDirectory() as d:
        stage = Path(d)
        app = stage / "app"
        toolbox = stage / "toolbox"
        source = ROOT / "examples/cairn"
        shutil.copytree(ROOT / "app/components", toolbox / "components")
        shutil.copytree(ROOT / "examples/projects/components", toolbox / "components", dirs_exist_ok=True)
        shutil.copyfile(ROOT / "app/style.luau", toolbox / "style.luau")
        shutil.copytree(source / "mods", app / "mods")
        shutil.copyfile(source / "style.luau", app / "style.luau")
        shell = (source / "main.luau").read_text()
        view = '{ title = "View", items = {'
        if shell.count(view) != 1:
            raise ValueError("Cairn menu changed")
        reload_item = '{ label="Reload", command="reload", shortcut="secondary-r" },'
        (app / "main.luau").write_text(shell.replace(view, view + "\n        " + reload_item))
        executable = stage / "rune"
        shutil.copy2(binary, executable)
        events = HERE / "events.json"
        with (out / "inputs.sha256").open("x") as log:
            for path in sorted(stage.rglob("*")):
                if path.is_file():
                    print(sha(path), path.relative_to(stage), sep="  ", file=log)
            print(sha(events), "events.json", sep="  ", file=log)
            print(sha(SAVED), SAVED.relative_to(ROOT), sep="  ", file=log)
        for variant in ("kept", "closed"):
            if variant == "closed":
                (app / MOD).write_text(previous)
            target = out / f"palette-{variant}.png"
            with (out / f"{variant}.log").open("xb") as log:
                subprocess.run([executable, "--no-user", "--snap", target, "--size", "1387x720",
                                "--scale", "1", "--at", "2.3", "--script", events],
                               cwd=stage, stdin=subprocess.DEVNULL, stdout=log,
                               stderr=subprocess.STDOUT, check=True, timeout=45)
            print(sha(target), target.name)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    capture(args.binary.resolve(), args.out.resolve())
