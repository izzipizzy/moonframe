"""Relink the pinned macOS backend with each GPUI rlib. No cargo or registry writes."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tomllib

here = Path(__file__).resolve().parent
cache, base = [Path(s).resolve() for s in sys.argv[1:3]]
arm, task = sys.argv[3:]
assert arm in ("custom", "revised")
root = base / arm if arm=="custom" else base / "after"
root.mkdir(exist_ok=True)
paths, libs, builds, records = set(), {}, {}, {}
for line in (base/"artifacts.jsonl").read_text().splitlines():
    d=json.loads(line)
    if d["reason"]=="compiler-artifact":
        for filename in d["filenames"]:
            if filename.endswith((".rlib",".so",".dylib")):
                paths.add("dependency="+str(Path(filename).parent))
                key=d["target"]["name"]
                if key not in libs or (key=="semver" and "serde" in d["features"]):
                    libs[key]=Path(filename)
                    records[key]=d
    if d["reason"]=="build-script-executed":
        paths.update(d["linked_paths"])
        builds[d["package_id"]]=d["out_dir"]
args, _ = json.loads((base/"args.json").read_text())
for index, arg in enumerate(args):
    if arg=="--extern":
        key,filename=args[index+1].split("=",1)
        f=Path(filename).with_suffix(".rlib")
        if f.exists():
            libs[key] = f
libs["gpui"], = ((cache if arm=="custom" else base)/"rlib").glob("libgpui*.rlib")
libs["font_kit"]=libs["zed_font_kit"]
platforms=["gpui_platform_apple","gpui_platform_macos","gpui_platform"]

def log(path):
    print(path.name, hashlib.sha256(path.read_bytes()).hexdigest(), flush=True)

def build(cmd, deps, env):
    cmd += ["-L","dependency="+str(root)]
    for key in deps:
        cmd.extend(["--extern",key+"="+str(libs[key])])
    for path in sorted(paths):
        cmd.extend(["-L",path])
    result=subprocess.run(cmd,env=env)
    if result.returncode:
        sys.exit(result.returncode)

log(libs["gpui"])
if task in ("app","platform"):
    for key in platforms:
        d=records[key]
        src=Path(d["target"]["src_path"])
        manifest=src.parent.parent
        toml=tomllib.loads((manifest/"Cargo.toml").read_text())
        deps=set(toml["dependencies"])
        for cfg, tables in toml.get("target",{}).items():
            if 'target_os = "macos"' in cfg and not cfg.startswith('cfg(not'):
                deps.update(tables.get("dependencies",{}))
        deps={k.replace("-","_") for k in deps}
        deps.difference_update({"objc2_screen_capture_kit", "objc2_core_media"})
        out=root/("lib"+key+".rlib")
        if task=="platform":
            env=dict(os.environ,CARGO_MANIFEST_DIR=str(manifest),CARGO_PKG_VERSION="0.3.0",CARGO_PKG_NAME=key)
            if d["package_id"] in builds:
                env["OUT_DIR"]=builds[d["package_id"]]
            cmd=["rustc","--edition="+toml["package"]["edition"],"--crate-name",key,"--crate-type","lib",
                 "-C","metadata=overlap_"+arm,"--out-dir",str(root),str(src)]
            for feature in d["features"]:
                cmd.extend(["--cfg",'feature="'+feature+'"'])
            print("platform", key, sorted(d["features"]),flush=True)
            build(cmd,sorted(deps),env)
        libs[key]=out
        log(out)
    if task=="platform":
        sys.exit()
    source=here/"app.rs"
    binary=root/"probe-app"
    deps=["gpui","gpui_platform"]
    extra=[]
else:
    assert task in ("tests","pointer")
    source=root/"tests.rs"
    body=(cache/"upstream_tests.rs").read_text()
    fixture=(here/"overlap.rs").read_text()
    def adapt(s):
        return s.replace("window.handle_a11y_action(", "window.probe_action(").replace(
            "window.a11y.debug.last_tree_update.clone().unwrap()", "window.probe_tree()")
    source.write_text("mod listener_press {\n"+adapt(body)+"\n}\nmod overlap {\n"+adapt(fixture).replace("crate::window::a11y::debug::overlap::Layers","crate::overlap::Layers")+"\n}\n")
    binary=root/task
    if task=="pointer":
        source=root/"pointer.rs"
        source.write_text(adapt((here/"pointer.rs").read_text()))
    deps=["gpui"]
    extra=["--test"]
log(source)
build(["rustc","--edition=2024",str(source),*extra,"-o",str(binary),
       "-C","linker="+str(here.parent/"presentation/clang")],deps,os.environ)
log(binary)
