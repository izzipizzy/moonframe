"""Change only the click schedule in the verified reader-display payload."""
import hashlib
import io
from pathlib import Path
import sys
import tarfile

KIT = Path(__file__).resolve().parents[1]
RAW = KIT / "raw/reader-offset"
DISPLAY = KIT / "raw/reader-display"


def offset_ns(launch, draw):
    """Alternate the requested gap by quartet. Reverse it halfway through."""
    late = ((draw - 4) // 4 % 2) ^ (launch > 4)
    return 100_000_000 + late * 8_333_333


def timed_source():
    import inspect
    text = (KIT / "reader-display/run.py").read_text()
    needle = "            for i in range(CLICKS):\n"
    if text.count(needle) != 1:
        raise ValueError("unknown guest runner")
    # Mach ticks have the same timebase as the preceding display label.
    code = '''            wait = ctypes.CDLL(None).mach_wait_until
            wait.argtypes = [ctypes.c_uint64]
            wait.restype = ctypes.c_int
            numer, denom = record["ready"][:2]
            for i in range(CLICKS):
                if i >= 3:
                    previous = record["clicks"][-1][0][4]
                    nanos = offset_ns(record["launch"], i+1)
                    deadline = previous + (nanos * denom + numer - 1) // numer
                    if wait(deadline) != 0:
                        raise RuntimeError("guest wait failed")
'''
    return (inspect.getsource(offset_ns) + "\n\n" + text.replace(needle, code)).encode()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def payload():
    hashes = (DISPLAY / "payload.sha256").read_text()
    run = (KIT / "reader-display/run.py").read_bytes()
    old = digest(run) + "  run.py\n"
    if hashes.count(old) != 1:
        raise ValueError("guest source does not match original manifest")
    return hashes.replace(old, digest(timed_source()) + "  run.py\n").encode()


def prepare(source, work):
    manifest = payload()
    expected = {name: sha for sha, name in
                (line.split("  ") for line in manifest.decode().splitlines())}
    with tarfile.open(source) as original, tarfile.open(work / "hosts.tar", "x") as dst:
        for name in [*expected, "payload.sha256"]:
            if name == "payload.sha256":
                body = manifest
            elif name == "run.py":
                body = timed_source()
            else:
                body = original.extractfile(name).read()
            if name in expected and digest(body) != expected[name]:
                raise ValueError(name)
            item = tarfile.TarInfo(name)
            item.size = len(body)
            item.mode = 0o755 if name in ("gpui", "rune") else 0o644
            dst.addfile(item, io.BytesIO(body))
    with (work / "payload.sha256").open("xb") as out:
        out.write(manifest)


if __name__ == "__main__":
    prepare(Path(sys.argv[1]), Path(sys.argv[2]))
