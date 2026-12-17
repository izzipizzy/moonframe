"""Stage original instrumented hosts and a private, self-driving fixture."""
import argparse
from hashlib import sha256
from pathlib import Path
import shutil
import tarfile

HERE = Path(__file__).resolve().parent
RAW = HERE.parent/"raw/reader-present"


def once(src, a, b):
    assert src.count(a) == 1, a
    return src.replace(a,b)


def generate(original, addition):
    text = original[original.index("#import"):]
    text = once(text, "static char sequenceKey, bufferKey;", "static char sequenceKey, bufferKey, textureKey;")
    text = once(text, "    mark(command, objc_getAssociatedObject(pass.colorAttachments[0].texture, &sequenceKey));", """    id<MTLTexture> target = pass.colorAttachments[0].texture;
    if (objc_getAssociatedObject(pass.colorAttachments[0].resolveTexture, &sequenceKey))
        target = pass.colorAttachments[0].resolveTexture;
    if (objc_getAssociatedObject(target, &sequenceKey))
        objc_setAssociatedObject(command, &textureKey, target, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    mark(command, objc_getAssociatedObject(pass.colorAttachments[0].texture, &sequenceKey));""")
    text = once(text, "        mark(command, number);", """        mark(command, number);
        objc_setAssociatedObject(command, &textureKey, d.texture, OBJC_ASSOCIATION_RETAIN_NONATOMIC);""")
    text = once(text, "static void forward(", addition+"\nstatic void forward(")
    text = once(text, "    [command addCompletedHandler:", """    id<MTLBuffer> sample = copyCode(command, objc_getAssociatedObject(command, &textureKey));
    objc_setAssociatedObject(command, &textureKey, nil, OBJC_ASSOCIATION_ASSIGN);
    [command addCompletedHandler:""")
    text = once(text, '        event("complete",', '        inspectCode(seq, sample, tick);\n        event("complete",')
    text = once(text, "    Drawable d = next(layer, sel);", """    if (layer.framebufferOnly) layer.framebufferOnly = NO;
    Drawable d = next(layer, sel);""")
    text = text[:text.index("// A CV reference")] + text[text.index("// CAMetalDisplayLink"):]
    return once(text, "    dispatch_async(dispatch_get_main_queue(), ^{ observeRefresh(); });", "")


def sha(file):
    return sha256(file.read_bytes()).hexdigest()


def load_manifest(file):
    return {name:digest for digest,name in (s.split("  ") for s in file.read_text().splitlines())}


def stage(work, payload, rebuilt):
    root = work/"package"
    root.mkdir()
    hashes = load_manifest(RAW/"base.sha256")
    if rebuilt:
        alternate = load_manifest(rebuilt)
        for host in ("gpui","rune"):
            hashes[host] = alternate[host]
    with tarfile.open(payload,"r:") as tar:
        for key,digest in hashes.items():
            if not (key.startswith("app/") or key in ("gpui","rune","session.swift")):
                continue
            member, = [m for m in tar if m.name == key]
            assert member.isfile() and 0 < member.size <= 256*1024**2
            path = root/key
            path.parent.mkdir(parents=True,exist_ok=True)
            with path.open("xb") as output:
                shutil.copyfileobj(tar.extractfile(member), output)
            assert sha(path) == digest
            if key in ("gpui","rune"):
                path.chmod(0o755)
    (root/"app/providers/pulse").mkdir(parents=True)
    for name in ("pulse.py","provider.toml"):
        shutil.copyfile(HERE/name, root/"app/providers/pulse"/name)
    shutil.copyfile(HERE/"inbox.luau",root/"app/mods/inbox/main.luau")
    for name in ("run.py","build.sh"):
        shutil.copyfile(HERE/name,root/name)
    (root/"Probe.m").write_text(generate((RAW/"Base.m").read_text(),(HERE/"Read.m").read_text()))
    files = sorted(str(path.relative_to(root)) for path in root.rglob("*") if path.is_file())
    (root/"manifest").write_text("".join(f"{sha(root/name)}  {name}\n" for name in files))
    with tarfile.open(work/"trial.tar","x") as archive:
        for file in files+["manifest"]:
            archive.add(root/file,file)
    print(sha(work/"trial.tar"),"trial.tar")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    parser = argparse.ArgumentParser()
    parser.add_argument("work", type=Path)
    parser.add_argument("payload", type=Path)
    parser.add_argument("--rebuilt", type=Path)
    args = parser.parse_args()
    stage(args.work,args.payload,args.rebuilt)
