"""Reuse the exact shipping binaries, their session restoration tool and Metal hook."""
from pathlib import Path
import hashlib
import shutil
import sys
import tarfile

HERE = Path(__file__).resolve().parent
SOURCE = HERE.parent / "raw/notify/payload.sha256"


def stage(dest, source):
    expected = {k:v for v,k in (line.split() for line in SOURCE.read_text().splitlines())}
    (dest/"app/providers/echo").mkdir(parents=True)
    (dest/"app/mods/inbox").mkdir(parents=True)

    def check(key, data):
        if hashlib.sha256(data).hexdigest() != expected[key]:
            raise ValueError(key)
        return data

    for key, version in (("gpui","before"),("rune","after")):
        shutil.copy2(source/version,dest/version)
        check(key,(dest/version).read_bytes())
    with tarfile.open(source/"window/hosts.tar") as payload:
        def get(name):
            return check(name,payload.extractfile(name).read())
        (dest/"session.swift").write_bytes(get("session.swift"))
        (dest/"app/style.luau").write_bytes(get("app/style.luau").replace(
            b"animation_speed = 1,",b"animation_speed = 0,"))
        original = get("Submit.m").decode()
    hook = original[:original.index("// Encode 0xD3")] + (HERE/"observe.m").read_text()
    hook += "\n" + original[original.index("static void submit(Buffer"):]
    hook = hook.replace("stripe(cb, tex, n)", "readPixel(cb, tex, n)").replace(
        '        logTime("complete", n, at, done.status, bytes.length);',
        '''        const uint32_t rgb = bytes ? *(uint32_t *)bytes.contents & 0xffffff : 0;
        logTime("complete", n, at, done.status, rgb);''').replace(
        "    acquire = (void *)hook", """    original = (void *)hook([NSWindow class], @selector(sendEvent:), (IMP)receipt);
    acquire = (void *)hook""")
    (dest/"Watch.m").write_text(hook)
    for name,width,to,title in (("main.luau",660,"inbox","Main"),("mods/inbox/main.luau",420,"shell","Peer")):
        text = (HERE/"window.luau").read_text()
        (dest/"app"/name).write_text(text.replace("WIDTH",str(width)).replace("OTHER",to).replace("TITLE",title))
    shutil.copyfile(HERE/"worker.py",dest/"app/providers/echo/worker.py")
    shutil.copyfile(HERE.parent/"drain-async/provider.toml.txt",dest/"app/providers/echo/provider.toml")
    for name in ("run.py","driver.swift"):
        shutil.copyfile(HERE/name,dest/name)
    entries = [f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.relative_to(dest)}\n"
               for p in sorted(dest.rglob("*")) if p.is_file()]
    (dest/"payload.sha256").write_text("".join(entries))


if __name__ == "__main__":
    stage(*map(Path,sys.argv[1:]))
