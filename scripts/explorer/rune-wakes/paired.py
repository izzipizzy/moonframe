"""Run a matched on/off comparison with one optional-policy executable."""
from pathlib import Path
import sys
import tarfile
import io

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / 'reader-submit'))
import guest_submit as host
from payload import sha


def driver(text):
    text = text.replace("            record[\"probe_lines\"]", r'''            record["rules"] = [list(map(int,v)) for v in re.findall(
                rb"mf_rule (\d+) (\d+) (\d+) (\d+)", data)]
            record["probe_lines"]''')
    text = text.replace("        for host, first, run in schedule(args.rounds):",
        """        for host, first, run, opt in ((h,f,r,opt) for h,f,r in schedule(args.rounds)
                                     for opt in ([0,1] if r % 2 else [1,0])):""")
    text = text.replace("            row = dict(tagged=", "            row = dict(opt=opt, tagged=")
    return text.replace("        app = None", """        env.pop("MF_SKIP_MAIN", None)
        if record["opt"]:
            env["MF_SKIP_MAIN"] = "1"
        app = None""")


def package(work):
    updates = {"rune": (work/"candidate").read_bytes(),
               "run.py": driver((work/"driver.py").read_text()).encode()}
    compile(updates["run.py"], "run.py", "exec")
    lines = (work/"payload.sha256").read_text().splitlines()
    data = dict(line.split("  ")[::-1] for line in lines)
    data.update({name:sha(blob) for name,blob in updates.items()})
    updates["payload.sha256"] = "".join(f"{v}  {k}\n" for k,v in sorted(data.items())).encode()
    (work/"pair.sha256").write_bytes(updates["payload.sha256"])
    with tarfile.open(work/"pair.tar","x") as out:
        for name, blob in updates.items():
            info = tarfile.TarInfo(name)
            info.size = len(blob)
            info.mode = 0o755 if name == "rune" else 0o644
            out.addfile(info, io.BytesIO(blob))
    print(sha((work/"pair.tar").read_bytes()), "pair.tar")


if __name__ == "__main__":
    work, action = Path(sys.argv[1]), sys.argv[2]
    if action == "package":
        package(work)
        sys.exit()
    if not (work.parent/"perf.go").exists() or (work.parent/"perf.release").exists():
        raise SystemExit("outside slot")
    if action == "deploy":
        host.transfer(host.guest(work), work/"pair.tar", False)
        print(host.execute(work, """
shasum -a 256 -c payload.sha256 compiled.sha256 >/dev/null
tar xf pair.tar
shasum -a 256 -c payload.sha256 compiled.sha256
rm pair.tar
"""))
    else:
        rounds = {"check":"0", "left":"1 2 3 4", "right":"5 6 7 8"}[action]
        try:
            print(host.execute(work, f"""
shasum -a 256 -c payload.sha256 compiled.sha256 >/dev/null
python3 -IB run.py {action} {rounds}
""", 150))
        finally:
            host.transfer(host.guest(work), work/(action+".jsonl"), True)
