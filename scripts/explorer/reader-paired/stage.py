"""Copy only core. All injected source and Cargo output remain in scratch."""
from pathlib import Path
import shutil
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
CORE = "crates/moonframe-core"
SRC = CORE + "/src/"
FIELDS = SRC + "read/fields.rs"
RAW = HERE.parent / "raw/reader-paired"


def stage(dest):
    if dest.resolve().is_relative_to(ROOT) or (dest / "crates").exists():
        raise SystemExit("use a new scratch directory outside the checkout")
    (dest / "crates").mkdir(parents=True)
    for path in ROOT.iterdir():
        if path.name in ("crates", "target", ".git"):
            continue
        if path.name in ("Cargo.toml", "Cargo.lock"):
            shutil.copyfile(path, dest / path.name)
        elif (path.is_dir() and not path.name.startswith(".")) or path.name in (
                ".cargo", ".claude", "rust-toolchain.toml"):
            (dest / path.name).symlink_to(path)
    for path in (ROOT / "crates").iterdir():
        target = dest / "crates" / path.name
        if path.name == "moonframe-core":
            shutil.copytree(path, target)
        else:
            target.symlink_to(path)


if __name__ == "__main__":
    stage(Path(sys.argv[1]))
