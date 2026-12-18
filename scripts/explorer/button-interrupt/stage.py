"""Prepare a private workspace, leaving sources, lockfiles and registry intact."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys

here = Path(__file__).resolve().parent
root = here.parents[2]
base = Path(sys.argv[1]).resolve()
dest = base / "project"
assert not base.is_relative_to(root)
if not (dest / "crates").exists():
    (dest / "crates").mkdir(parents=True)
    for path in root.iterdir():
        if path.name in ("crates", "target", ".git"):
            continue
        if path.name in ("Cargo.toml","Cargo.lock"):
            shutil.copyfile(path, dest / path.name)
        elif (path.is_dir() and not path.name.startswith(".")) or path.name in (".cargo",".claude","rust-toolchain.toml"):
            (dest / path.name).symlink_to(path)
    for path in (root / "crates").iterdir():
        target = dest / "crates" / path.name
        if path.name == "moonframe":
            shutil.copytree(path, target)
        else:
            target.symlink_to(path)
    example = here / "example.rs"
    gpui, = (Path.home()/".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")
    patched = base / "gpui"
    shutil.copytree(gpui, patched)
    (patched / "src/elements/div").mkdir(exist_ok=True)
    patch = here.parent / "focus-policy/gpui.patch"
    for f in [root/"Cargo.lock",example,patch,gpui/"src/elements/div.rs"]:
        print(f.name,hashlib.sha256(f.read_bytes()).hexdigest())
    with patch.open() as diff:
        subprocess.run(["patch","-F0","-p1"],cwd=patched,stdin=diff,check=True)
    print("patched",hashlib.sha256((patched/"src/elements/div.rs").read_bytes()).hexdigest())
if sys.argv[2:] == ["guest"]:
    src = dest / "crates/moonframe"
    assert src.resolve().is_relative_to(dest)
    (src/"examples").mkdir(exist_ok=True)
    shutil.copyfile(here/"example.rs",src/"examples/gesture.rs")
    app = src/"src/app.rs"
    shutil.copyfile(here/"pipe.rs",src/"src/gesture_pipe.rs")
    text = (root/"crates/moonframe/src/app.rs").read_text()
    anchor = '        let joined = Hub::join('
    if 'gesture_updates(cx);' not in text:
        assert text.count(anchor) == 1
        app.write_text(text.replace(anchor,'        #[cfg(not(test))]\n        gesture_updates(cx);\n'+anchor)
                       + '\ninclude!("gesture_pipe.rs");\n')
    print("guest-app.rs",hashlib.sha256(app.read_bytes()).hexdigest())
elif (here / "interrupt.rs").exists():
    folder = dest/"crates/moonframe/src/e2e"
    parent = folder.with_suffix(".rs")
    assert folder.resolve().is_relative_to(dest)
    if "mod interrupt;" not in parent.read_text():
        parent.write_text(parent.read_text()+"\nmod interrupt;\n")
    for name in ("interrupt.rs","main.luau"):
        shutil.copyfile(here/name, folder/name)
        print(name,hashlib.sha256((folder/name).read_bytes()).hexdigest())
