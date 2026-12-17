"""Export private scratch evidence into a new, path-independent study directory."""
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tarfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from replay import ARMS, HERE, TARGETS, manifest, require, tables, verify

cache, root, raw = (Path(p).resolve() for p in sys.argv[1:4])
kit = HERE.parent
package, = Path.home().glob(".cargo/registry/src/index.crates.io-*/gpui-0.3.0")
archive, = Path.home().glob(".cargo/registry/cache/index.crates.io-*/gpui-0.3.0.crate")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def sha(path):
    return digest(path.read_bytes())


def files(folder):
    return {str(p.relative_to(folder)): sha(p) for p in folder.rglob("*")
            if p.is_file() and p.name != ".cargo-ok"}


def tree(rows):
    return digest(json.dumps(rows, sort_keys=True).encode())


def clean(path):
    text = path.read_text()
    for source, replacement in ((str(root), "SCRATCH"), (str(root).removeprefix("/private"), "SCRATCH"),
                                (str(kit.parents[1]), "REPO"), (str(Path.home()), "HOME")):
        text = text.replace(source, replacement)
    return re.sub(r"/(?:private/)?var/folders/[^\s:]+", "TEMP", text)


def save(path, data):
    path.write_text(json.dumps(data, indent=2, sort_keys=True) + "\n")


def inputs():
    args, _ = json.loads((cache / "args.json").read_text())
    deps = [Path(arg.split("=", 1)[1].replace(".rmeta", ".rlib"))
            for i, arg in enumerate(args) if args[i - 1] == "--extern"]
    with tarfile.open(archive) as tar:
        published = {m.name.split("/", 1)[1]: digest(tar.extractfile(m).read())
                     for m in tar if m.isfile()}
    baseline = files(package)
    require(published == baseline, published.keys() ^ baseline.keys())
    trees = {"registry": tree(baseline), "archive": tree(published)}
    changes = {}
    backups = {}
    for arm in (*ARMS, "reverse", "fixed_reverse"):
        source = files(root / arm / "crates/gpui")
        # BSD patch keeps the first patch's Div as a backup after line offsets.
        if arm in ("both", "reverse", "fixed_both", "fixed_reverse") and "src/elements/div.rs.orig" in source:
            first = {"both": "gesture", "fixed_both": "fixed"}.get(arm, "overlap")
            backups[arm] = source.pop("src/elements/div.rs.orig")
            require(backups[arm] == changes[first]["src/elements/div.rs"], arm + " backup")
        trees[arm] = tree(source)
        require(baseline.keys() <= source.keys(), arm + " lost files")
        changes[arm] = {k: v for k, v in source.items() if baseline.get(k) != v}
    for arm, study in (("gesture", "gesture-bindings"), ("overlap", "overlap-press"),
                       ("fixed", "binding-suite")):
        patch = (kit / study / "gpui.patch").read_text()
        require(set(re.findall(r"^\+\+\+ b/(.+)$", patch, re.M)) == changes[arm].keys(), arm)
    require(changes["both"].keys() == changes["gesture"].keys() | changes["overlap"].keys(),
            "unexpected combined file changes")
    require(changes["fixed_both"].keys() == changes["fixed"].keys() | changes["overlap"].keys(),
            "unexpected corrected file changes")
    scripts = [*HERE.glob("*.py"), HERE / "gpui.patch", kit / "presentation/clang", kit / "gesture-bindings/gpui.patch",
               kit / "overlap-press/gpui.patch"]
    return {
        "compiler": subprocess.check_output([args[0], "-Vv"], text=True),
        "features": [s for s in args if s.startswith("feature=")],
        "vcs": json.loads((package / ".cargo_vcs_info.json").read_text()),
        "package": {archive.name: sha(archive), "Cargo.lock": sha(package / "Cargo.lock")},
        "fonts": files(root / "assets"),
        "cache": {name: sha(cache / name) for name in ("args.json", "artifacts.jsonl")},
        "extern": {path.name: sha(path) for path in deps},
        "kit": {str(p.relative_to(kit)): sha(p) for p in scripts},
        "trees": trees, "changed": changes, "div_backups": backups,
        "headless": {a: tree(files(root / a / "headless")) for a in ARMS},
        "binaries": {a: {name: sha(root / a / name) for name in
                         ("gpui", "libgpui.rlib", *TARGETS[1:-1])} for a in ARMS},
    }


raw.mkdir(parents=True, exist_ok=False)
save(raw / "inputs.json", inputs())
for arm in ARMS:
    folder, out = root / arm, raw / arm
    out.mkdir()
    save(out / "exit.json", {t: int((folder / f"{t}.exit").read_text()) for t in TARGETS})
    for target in TARGETS:
        for suffix in ("log", "list"):
            name = f"{target}.{suffix}"
            (out / (name if suffix == "log" else name + ".log")).write_text(clean(folder / name))
    if (folder / "lib.bindings").exists():
        (out / "bindings.log").write_text(clean(folder / "lib.bindings"))
    builds = [folder / "patch.log", *sorted(folder.glob("*.build"))]
    (out / "build.log").write_text("".join(f"== {p.name} ==\n{clean(p)}\n" for p in builds))
(raw / "reverse.log").write_text(clean(root / "reverse/patch.log"))
(raw / "fixed_reverse.log").write_text(clean(root / "fixed_reverse/patch.log"))
pilots = [*sorted(root.glob("pilot*.log")), *sorted(root.glob("*/partial.*"))]
if pilots:
    (raw / "pilots.log").write_text("".join(
        f"== {p.relative_to(root)} ==\n{clean(p)}\n" for p in pilots))
for name, data in tables(raw).items():
    (raw / name).write_bytes(data)
(raw / "checksums.sha256").write_bytes(manifest(raw))
verify(raw)
