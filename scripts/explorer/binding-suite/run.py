"""Run one arm serially, retaining the unfiltered lists, results and exit codes."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tomllib

cache, root = (Path(p).resolve() for p in sys.argv[1:3])
arm = sys.argv[3]
folder = root / arm
src = folder / "crates/gpui"
kit = Path(__file__).resolve().parents[1]
args, cargo = json.loads((cache / "args.json").read_text())
env = dict(os.environ, **cargo)
env["CARGO_MANIFEST_DIR"] = str(src)
for key in ("SEED", "ITERATIONS", "RUST_TEST_THREADS"):
    env.pop(key, None)
assert not any(k.startswith("PROPTEST_") for k in env)
manifest = tomllib.loads((src / "Cargo.toml").read_text())
targets = {row["name"]: row["path"] for row in manifest["test"]}
examples = ("animation", "image", "image_gallery", "input", "testing", "view_example")
for example in manifest["example"]:
    if example["name"] in examples:
        targets[example["name"]] = example["path"]
assert set(examples) <= targets.keys()
common = ["--edition=2024", "--extern", f"gpui={folder}/libgpui.rlib",
          "-C", f"linker={kit}/presentation/clang", "-C", "codegen-units=2"]
for index, value in enumerate(args):
    if value in ("--cfg", "-L", "--extern"):
        common.extend([value, args[index + 1].replace(".rmeta", ".rlib")])


search = set()
for line in (cache / "artifacts.jsonl").read_text().splitlines():
    item = json.loads(line)
    if item["reason"] == "compiler-artifact":
        search.update("dependency=" + str(Path(f).parent) for f in item["filenames"]
                      if Path(f).suffix in (".rlib", ".dylib", ".so"))
    elif item["reason"] == "build-script-executed":
        search.update(item["linked_paths"])
for directory in sorted(search.difference(common)):
    common.extend(["-L", directory])


def headless():
    # The published manifest omits gpui_platform. Disable desktop entry points
    # only, retaining the example modules and all their tests in a second tree.
    copy = folder / "headless"
    if not copy.exists():
        shutil.copytree(src / "examples", copy / "examples")
    for name in examples:
        path = targets[name]
        text = (src / path).read_text()
        for line in ("use gpui_platform::application;", "fn run_example() {", "fn main() {"):
            text = text.replace("\n" + line, "\n#[cfg(not(test))]\n" + line)
        (copy / path).write_text(text)
    return copy


def execute(command, suffix, check=True):
    with (folder / f"{name}.{suffix}").open("wb") as out:
        result = subprocess.run(command, env=env, cwd=src, stdout=out, stderr=subprocess.STDOUT)
    if check:
        if result.returncode:
            sys.exit(f"check {arm}/{name}.{suffix} ({result.returncode})")
    else:
        (folder / f"{name}.exit").write_text(f"{result.returncode}\n")
        print(name, result.returncode, flush=True)


for name in sys.argv[4:] or ["lib", *targets, "doc"]:
    if name == "doc":
        command = [str(Path(args[0]).with_name("rustdoc")), "--test", "src/gpui.rs",
                   "--crate-name", "gpui", *common]
        execute([*command, "--test-args=--list"], "list")
        execute([*command, "--test-args=--test-threads=1"], "log", False)
        continue
    exe = folder / ("gpui" if name == "lib" else name)
    if name != "lib":
        path = (headless() if name in examples else src) / targets[name]
        execute([args[0], "--test", "--crate-name", name, str(path), *common,
                 "-o", str(exe)], "build")
    execute([exe, "--list"], "list")
    execute([exe, "--test-threads=1"], "log", False)

    if name == "lib" and arm in ("gesture", "both", "fixed", "fixed_both"):
        execute([exe, "--test-threads=1", "elements::div::bindings::", "--nocapture"], "bindings")
