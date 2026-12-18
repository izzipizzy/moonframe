"""Redact local prefixes in the new build logs. Keep the large linker diagnostic compressed."""
import gzip
from pathlib import Path
import re
import sys

root = Path(sys.argv[1])
for path in sorted(root.glob("build-*.log")):
    text = path.read_text()
    text = text.replace(str(Path.cwd()), "<repo>").replace(str(Path.home()), "<home>")
    text = re.sub(r"(?:/private)?/tmp/mf-delivery\.[\w-]+", "<scratch>", text)
    text = re.sub(r"(?:/private)?/var/folders/[^/ ]+/[^/ ]+/T/", "<tmp>/", text)
    assert "/Users/" not in text
    if len(text) > 250000:
        packed = path.with_suffix(".log.gz")
        data = text.encode()
        with packed.open("xb") as stream:
            stream.write(gzip.compress(data, mtime=0))
        assert gzip.decompress(packed.read_bytes()) == data
        path.unlink()
    else:
        path.write_text(text)
