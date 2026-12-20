"""Stage the review worker and fixture in a new private Cargo workspace."""
from pathlib import Path
import shutil
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
CAP = "crates/moonframe-core/src/workspace/capture"
PROV = "crates/moonframe-providers/src/window_agent/proposal/module.rs"
JOB = CAP + "/edit/library/job.rs"
REPLAY = CAP + "/replay.rs"
TEST = "crates/moonframe-providers/tests/replay_stages.rs"


def stage(dest):
    if dest.resolve().is_relative_to(ROOT) or (dest / "crates").exists():
        raise SystemExit("use a fresh scratch directory outside checkout")
    (dest / "crates").mkdir(parents=True)
    for path in ROOT.iterdir():
        if path.name in ("crates", "target", ".git"):
            continue
        if path.name in ("Cargo.toml", "Cargo.lock"):
            shutil.copyfile(path, dest / path.name)
        elif (path.is_dir() and not path.name.startswith(".")) or path.name in (".cargo", ".claude", "rust-toolchain.toml"):
            (dest / path.name).symlink_to(path)
    for path in (ROOT / "crates").iterdir():
        target = dest / "crates" / path.name
        if path.name in ("moonframe-core", "moonframe-providers"):
            shutil.copytree(path, target)
        else:
            target.symlink_to(path)
    (dest / TEST).parent.mkdir(exist_ok=True)
    shutil.copyfile(HERE / "worker.rs", dest / TEST)


if __name__ == "__main__":
    stage(Path(sys.argv[1]))
