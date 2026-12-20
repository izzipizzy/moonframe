"""Pair the same Luau reader, animation speed and opening order across Rune versions."""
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
    # Keep transport filenames for guest cleanup. Both executables are Rune.
    start = text.index('            if host == "rune":')
    text = text[:start] + text[text.index("            yield host", start):]
    return text.replace('binary = record["host"]',
                        'binary = {"before": "gpui", "after": "rune"}[record["version"]]').replace(
        'host=host, first=first', 'host="rune", version="before" if host == "gpui" else "after", first=first'
    )


def package(work, original):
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
            if name in ("gpui", "rune"):
                version = "before" if name == "gpui" else "after"
                data = (work.parent / version).read_bytes()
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
