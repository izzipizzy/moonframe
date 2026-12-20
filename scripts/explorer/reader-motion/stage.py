"""Rebuild a balanced style control from the reader-submit payload."""
import gzip
import hashlib
import io
import json
from pathlib import Path
import sys
import tarfile

HERE = Path(__file__).resolve().parents[1]
SUBMIT = HERE / "raw/reader-submit"
RAW = HERE / "raw/reader-motion"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def driver(source):
    content = source.replace("            record[\"complete\"]", """            time.sleep(1.2)
            record["stop_us"] = int(now()*1e6)
            record["complete"]""")
    key = "                launch(row, now)"
    return content.replace(key, """                import hashlib
                style = Path("app/style.luau")
                initial = style.read_bytes()
                speed = int(run in (1, 2, 7, 8))
                active = initial.replace(b"animation_speed = 1,", b"animation_speed = 0,") if not speed else initial
                row.update(speed=speed, style=hashlib.sha256(active).hexdigest())
                try:
                    style.write_bytes(active)
                    launch(row, now)
                finally:
                    style.write_bytes(initial)""")


def manifest():
    src = json.loads(gzip.decompress((SUBMIT/"sources.json.gz").read_bytes()))
    data = {name: checksum for checksum, name in
            (line.split("  ") for line in (SUBMIT/"payload.sha256").read_text().splitlines())}
    source = src["staged/run.py"]
    assert sha(source.encode()) == data["run.py"]
    changed = driver(source).encode()
    assert b"stop_us" in changed and b"style.write_bytes(initial)" in changed
    data["run.py"] = sha(changed)
    return changed, data


if __name__ == "__main__":
    changed, data = manifest()
    dest = Path(sys.argv[2])
    replacement = Path(sys.argv[3]).read_bytes() if len(sys.argv) == 4 else None
    updates = {"run.py": changed}
    if replacement is not None:
        if not replacement or "rune" not in data:
            raise ValueError("missing Rune executable")
        updates["rune"] = replacement
        data["rune"] = sha(replacement)
    checks = "".join(f"{digest}  {name}\n" for name, digest in sorted(data.items())).encode()
    updates["payload.sha256"] = checks
    with tarfile.open(sys.argv[1]) as base, tarfile.open(dest/"hosts.tar", "x") as new:
        for name in (*data, "payload.sha256"):
            info = base.getmember(name)
            value = updates[name] if name in updates else base.extractfile(info).read()
            assert info.isfile() and (name == "payload.sha256" or sha(value) == data[name])
            info.size = len(value)
            new.addfile(info, io.BytesIO(value))
    (dest/"payload.sha256").write_bytes(checks)
    print(sha((dest/"hosts.tar").read_bytes()), "hosts.tar")
