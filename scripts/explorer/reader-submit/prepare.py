"""Attach the existing probe to two hash-verified development binaries in scratch."""
import argparse
import gzip
import hashlib
import io
import json
from pathlib import Path
import runpy
import tarfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
RAW = HERE.parent / "raw/reader-submit"
DISPLAY = HERE.parent / "raw/reader-display"
BINS = ("gpui", "rune")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def once(text, old, new):
    assert text.count(old) == 1, old
    return text.replace(old, new)


def probe(original):
    text = once(original, "#include <unistd.h>", "#include <unistd.h>\n#include <mach/mach_time.h>")
    text = once(text, "(long long)(CACurrentMediaTime() * 1e6)", "(long long)mach_absolute_time()")
    return text.replace("clockUs", "clockTicks")


def observer(original, submit):
    # Decode exactly the sample the color check accepted. A missing tag stays missing.
    decode = submit[submit.index("        func decode()"):submit.index("        trace.metadata += decode()")]
    assert "guard x >= 0" in decode
    patch = "        func patch(_ x: Int, _ y: Int) -> Bool {"
    decode += '''        func tag() -> String {
            return decode().map { String($0) }.joined(separator: " ")
        }
'''
    text = once(original, patch, decode + patch)
    for event in ("click", "marker"):
        line, = [s for s in text.splitlines() if f'emit("{event} ' in s and "calibration()" in s]
        text = once(text, line, once(line, r'\(calibration())', r'\(calibration()) \(tag())'))
    return text


def runner(timed):
    text = once(timed, '            env["MF_FIRST"]', '''            env.pop("DYLD_INSERT_LIBRARIES", None)
            env.pop("MF_FIXTURE_STRIPE", None)
            if record["tagged"]:
                env["MF_FIXTURE_STRIPE"] = "1"
                env["DYLD_INSERT_LIBRARIES"] = str(Path("Submit.dylib").resolve())
            env["MF_FIRST"]''')
    text = once(text, '            visible, x, y, *calibration', '''            record["pid"] = app.pid
            visible, x, y, *calibration''')
    text = once(text, "marker_clock=calibration)", "marker_clock=calibration[:3], tags=[calibration[3:]])")
    text = once(text, '                record["clicks"].append([receipt, after[count:]])',
                '''                record["tags"].append(receipt[9:])
                record["clicks"].append([receipt[:9], after[count:]])''')
    text = once(text, '            record["all"] = logs(log)', r'''            record["all"] = logs(log)
            data = os.pread(log.fileno(), os.fstat(log.fileno()).st_size, 0)
            record["metal"] = [[k.decode(), int(n), int(t), int(a), int(b)]
                for k,n,t,a,b in re.findall(rb"submit (\w+) (\d+) (\d+) (\d+) (\d+)", data)]
            record["metal_lines"] = data.count(b"submit ")''')
    return once(text, "row = dict(host=host,", 'row = dict(tagged=args.name != "control", host=host,')


def generate(sources, wide=True):
    code = {
        "Submit.m": probe(sources["Submit.m"]),
        "marker.swift": observer(sources["payload/marker.swift"], sources["submit.py"]),
        "run.py": runner(sources["timed_source"]),
    }
    if wide:
        hook = code["Submit.m"]
        for old,new in (("n > 255","n > 4095"), ("0xd3u << 16","0xd3u << 24"),
                        ("(unsigned)n << 8","(unsigned)n << 12"), ("255u -","4095u -"),
                        ("23 - x/8","31 - x/6")):
            hook = once(hook, old, new)
        code["Submit.m"] = hook
        swift = code["marker.swift"]
        for old,new in (("step in [4, 8]","step in [3, 6]"),
                        ("x + 23 * step","x + 31 * step"), ("0..<24","0..<32"),
                        ("code >> 16","code >> 24"), ("code >> 8","code >> 12"),
                        ("== 255","== 4095")):
            swift = once(swift, old, new)
        # The origin stays 128 physical pixels right of center.
        swift = swift.replace("cx + 16 * step", "cx + (step == 3 ? 64 : 128)")
        code["marker.swift"] = swift.replace("& 255)", "& 4095)")
    return code


def prepare(work, dest, base):
    previous = json.loads(gzip.decompress((base / "sources.json.gz").read_bytes()))
    sources = {k: v for k, v in previous.items() if k.startswith(("payload/", "clock/", "prepared/"))}
    for name in ("Submit.m", "submit.py"):
        sources[name] = (HERE.parent / "frame-submit" / name).read_text()
    sources["timed_source"] = runpy.run_path(str(HERE.parent / "reader-offset/prepare.py"))["timed_source"]().decode()
    sources["payload.sha256"] = (base / "payload.sha256").read_text()
    sources["timeline.py"] = (HERE.parent / "reader-display/timeline.py").read_text()
    assert (HERE/"timeline.py").read_text() == sources["timeline.py"]
    generated = generate(sources)
    manifest = dict()
    for line in sources["payload.sha256"].splitlines():
        digest, key = line.split("  ")
        assert digest == sha((work/key).read_bytes())
        if key not in BINS:
            assert (work/key).read_text() == sources["payload/"+key]
        manifest[key] = digest
    for key, value in generated.items():
        (work/("staged-"+key)).write_text(value)
        sources["staged/"+key] = value
        manifest[key] = sha(value.encode())
    checks = "".join(f"{digest}  {key}\n" for key,digest in sorted(manifest.items())).encode()
    with tarfile.open(work/"hosts.tar", "x") as archive:
        for key in [*manifest, "payload.sha256"]:
            if key == "payload.sha256":
                data = checks
            elif key in generated:
                data = generated[key].encode()
            else:
                data = (work/key).read_bytes()
            info = tarfile.TarInfo(key)
            info.size = len(data)
            info.mode = 0o755 if key in BINS else 0o644
            archive.addfile(info, io.BytesIO(data))
    with (dest/"sources.json.gz").open("xb") as output:
        output.write(gzip.compress(json.dumps(sources).encode(), mtime=0))
    with (dest/"payload.sha256").open("xb") as output:
        output.write(checks)
    print("payload", sha((work/"hosts.tar").read_bytes()))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("work", type=Path)
    parser.add_argument("--directory", type=Path, default=RAW)
    parser.add_argument("--base", type=Path, default=DISPLAY)
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("enable assertions")
    prepare(args.work, args.directory, args.base)
