"""Stage the bounded fixture by default. An explicit flag opens two dedicated test windows."""
import argparse
from pathlib import Path
import re
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory, TemporaryFile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from report import RAW, sha, hashes
from timing import EVENT, parse, tables

HOSTS = ("gpui", "rune")
VIEW = re.compile(r"checked_view(?: \d+){14}")


def prepare(payload, private, rebuilt=None):
    pinned = hashes(RAW/"reader-submit-payload.sha256")
    names = {k for k in pinned if k.startswith("app/")} | set(HOSTS)
    if rebuilt:
        local = hashes(rebuilt)
        for name in HOSTS:
            pinned[name] = local[name]
    with tarfile.open(payload, mode="r:") as archive:
        contents = archive.getmembers()
        for name in sorted(names):
            member, = [m for m in contents if m.name == name]
            if not member.isfile() or member.size > 256*1024**2:
                raise ValueError("expected a regular, bounded member")
            data = archive.extractfile(member).read()
            if sha(data) != pinned[name]:
                raise ValueError("unverified "+name)
            path = private/name
            path.parent.mkdir(exist_ok=True, parents=True)
            with path.open("xb") as output:
                output.write(data)
            if name in HOSTS:
                path.chmod(0o700)
    return "".join(f"{pinned[k]}  {k}\n" for k in sorted(names))


def check_views(lines):
    records = []
    for line in lines:
        assert VIEW.fullmatch(line)
        values = tuple(map(int,line.split()[1:]))
        nodes, errors, draw, old, count, selected, lo, _, start, viewed, read, end, _, hi = values
        assert lo <= start < viewed <= read < end <= hi and errors == 0
        if nodes == 1:
            assert (draw, old, count, selected) == (0, 0, 0, 0)
        else:
            assert (nodes, draw, old, count, selected) == (1397, len(records),
                    int("BAABABBA"[len(records)%8] == "A"), 96, 1)
            records.append(values)
    assert records


def run(program, mode, probe, private, out, name, smoke):
    env = dict(DYLD_INSERT_LIBRARIES=str(probe), MF_HARDWARE_PROBE="1", MF_FIRST="B",
               HOME=str(private), XDG_STATE_HOME=str(private/"state"), XDG_CACHE_HOME=str(private/"cache"),
               TMPDIR=str(private), PATH="/usr/bin:/bin", RUST_LOG="error")
    with TemporaryFile() as file:
        process = subprocess.Popen([program,mode],cwd=private,env=env,stdin=subprocess.PIPE,
                                   stdout=subprocess.DEVNULL,stderr=file)
        try:
            if smoke:
                process.wait(timeout=12)
            else:
                time.sleep(4)
        finally:
            code = process.poll()
            if code is None:
                process.terminate()
                try:
                    process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=3)
            process.stdin.close()
            file.seek(0)
            data = file.read(8*1024*1024+1)
            if len(data) > 8*1024*1024:
                raise ValueError("excessive diagnostics")
            lines = data.decode(errors="replace").splitlines()
            telemetry = [s for s in lines if EVENT.fullmatch(s)]
            views = [s for s in lines if VIEW.fullmatch(s)]
            log = "".join(s+"\n" for s in telemetry)
            (out/(name+".log")).write_text(log)
            (out/(name+".views")).write_text("".join(s+"\n" for s in views))
            if data.count(b"hardware ") != len(telemetry) or data.count(b"checked_view ") != len(views):
                raise ValueError("incomplete telemetry")
    if smoke:
        assert code == 0 and not views
    else:
        assert code is None, f"unexpected early exit {code}"
        check_views(views)
    return parse(name,log,detached=smoke)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("payload", type=Path, help="verified reader-submit hosts.tar")
    parser.add_argument("build", type=Path, help="output directory of build.sh")
    parser.add_argument("results", type=Path, help="new directory")
    parser.add_argument("--rebuilt-manifest", type=Path,
                        help="substitute a trusted local build's GPUI and Rune hashes")
    action = parser.add_mutually_exclusive_group()
    action.add_argument("--smoke", action="store_true", help="detached Metal only")
    action.add_argument("--open-visible-windows-on-dedicated-mac", action="store_true",
                        help="open GPUI and Rune in turn for four seconds each, may activate")
    args = parser.parse_args()
    out = args.results
    out.mkdir()
    build = args.build.resolve()
    probe = build/"Probe.dylib"
    visible = args.open_visible_windows_on_dedicated_mac
    if visible:
        model = subprocess.check_output(["sysctl","-n","hw.model"],text=True).strip()
        if not re.fullmatch(r"Mac[A-Za-z]*[0-9]+,[0-9]+",model):
            raise SystemExit("use a dedicated physical Mac")
        (out/"model.txt").write_text(model+"\n")
    with TemporaryDirectory() as work:
        private = Path(work)
        manifest = prepare(args.payload,private,args.rebuilt_manifest)
        manifest += f"{sha(probe.read_bytes())}  Probe.dylib\n"
        if args.smoke:
            manifest += f"{sha((build/'Passive').read_bytes())}  Passive\n"
        (out/"staged.sha256").write_text(manifest)
        print(manifest,end="")
        if not args.smoke and not visible:
            print("Staged only. No process launched.")
            return
        runs = []
        if args.smoke:
            for mode in ("direct", "manual", "link"):
                runs.append(run(build/"Passive",mode,probe,private,out,"smoke-"+mode,True))
        else:
            for host in HOSTS:
                runs.append(run(private/host,"--no-user",probe,private,out,host,False))
        for name, text in tables(runs).items():
            (out/name).write_text(text)
        print((out/"runs.csv").read_text(), end="")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable assertions")
    main()
