"""Replace only Rune and the scheduling/log selection in reader-instant."""
from pathlib import Path
import hashlib
import io
import sys
import tarfile

ROOT = Path(__file__).resolve().parents[1]
PIN = ROOT / "raw/reader-instant"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def driver(text):
    text = text.replace('HOSTS = ("gpui", "rune")', 'HOSTS = ("rune",)')
    return text.replace('            record["metal_lines"]', r'''            record["probe_lines"] = data.count(b"mf_wake ")
            record["probe"] = [[int(t), name.decode(), json.loads(values)] for t,name,values in
                re.findall(rb"mf_wake (\d+) ([^\n\[]+) (\[[0-9, ]*\])", data)]
            record["metal_lines"]''')


def package(work, original, binary):
    checks = (PIN / "payload.sha256").read_bytes()
    expected = dict(line.split("  ")[::-1] for line in checks.decode().splitlines())
    if sha(original.read_bytes()) != (PIN / "deploy.log").read_text().split()[1]:
        raise ValueError("fixed payload")
    with tarfile.open(original) as old, tarfile.open(work/"hosts.tar", "x") as output:
        for name, digest in list(expected.items()) + [("payload.sha256", sha(checks))]:
            info = old.getmember(name)
            data = old.extractfile(info).read()
            if not info.isfile() or sha(data) != digest:
                raise ValueError(name)
            if name == "run.py":
                data = driver(data.decode()).encode()
                compile(data, "run.py", "exec")
                (work / "driver.py").write_bytes(data)
            if name == "rune":
                data = binary.read_bytes()
            if name == "payload.sha256":
                data = "".join(f"{v}  {k}\n" for k,v in sorted(expected.items())).encode()
                (work / name).write_bytes(data)
            else:
                expected[name] = sha(data)
            info.size = len(data)
            output.addfile(info, io.BytesIO(data))
    print(sha((work/"hosts.tar").read_bytes()), "hosts.tar")


if __name__ == "__main__":
    package(*map(Path, sys.argv[1:]))
