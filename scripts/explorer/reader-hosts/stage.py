"""Prepare a disposable Cargo tree with a private checked-view clock."""
from pathlib import Path
import argparse
import gzip
import json
import shutil

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
FIELDS = "crates/moonframe-core/src/read/fields.rs"
MODULE = "crates/moonframe-core/src/module.rs"
DRIVER = "crates/moonframe-app/examples/window_agent.rs"


def probe(text):
    start = "        let previous = previous.map(|view| (view, checked));\n        let tree = self.run_view(app)?;"
    end = "        self.checked = read.checked;"
    assert text.count(start) == text.count(end) == 1
    return text.replace(start, """        let previous = previous.map(|view| (view, checked));
        let begin = std::time::Instant::now();
        let tree = self.run_view(app)?;
        let at = std::time::Instant::now();""").replace(end, """        let elapsed = at.elapsed().as_nanos();
        eprintln!("checked_view {} {} {} {}", read.total_nodes, read.base_problems.len(),
            at.duration_since(begin).as_nanos(), elapsed);
        self.checked = read.checked;""")


def driver(text):
    start = text.index(".app_dir(concat!")
    end = text.index(";", start)
    return text[:start] + '.app_dir(std::path::PathBuf::from("app"))' + text[end:]


def versions():
    path = HERE.parent / "raw/reader-replay/sources.json.gz"
    files = json.loads(gzip.decompress(path.read_bytes()))
    return {arm: files[arm + "/" + FIELDS] for arm in ("baseline", "candidate")}


def prepare(work, arm, originals=None):
    dest = work.resolve()
    if not __debug__ or dest.is_relative_to(ROOT):
        raise SystemExit("use a disposable workspace outside checkout")
    files = versions()
    assert files["candidate"] == (ROOT / FIELDS).read_text()
    if originals:
        for key, name in zip(files, ("before.rs", "after.rs"), strict=True):
            assert files[key] == (originals / name).read_text()
    if not (dest / "crates").exists():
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
            if path.name in ("moonframe-core", "moonframe-app"):
                shutil.copytree(path, target)
            else:
                target.symlink_to(path)
    for key, text in [(FIELDS, files[arm]), (MODULE, probe((ROOT / MODULE).read_text())),
                      (DRIVER, driver((ROOT / DRIVER).read_text()))]:
        path = dest / key
        assert path.resolve().is_relative_to(dest)
        if path.read_text() != text:
            path.write_text(text)
    print("staged", arm)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("work", type=Path)
    parser.add_argument("arm", choices=("baseline", "candidate"))
    parser.add_argument("--originals", type=Path)
    args = parser.parse_args()
    prepare(args.work, args.arm, args.originals)
