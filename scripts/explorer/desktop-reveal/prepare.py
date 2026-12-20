"""Extend only the private guest stage, keeping the published peer study unchanged."""

from pathlib import Path
import shutil
import sys

stage = Path(sys.argv[1])
shutil.copyfile(Path(__file__).with_name("reveal.swift"), stage / "reveal.swift")
source = (stage / "series.py").read_text()
line = "            final = snapshot(app.pid, None)"
if source.count(line) != 1:
    raise ValueError("unexpected peer driver")
source = source.replace(line, line + '''
            if not final["front"] or final["us"] <= gate[1]:
                raise ValueError("missing covered, acknowledged peer")
            reveal = json.loads(subprocess.check_output(
                ["./reveal", str(app.pid), str(final["main"]), str(final["peer"])], timeout=12))
            revealed = snapshot(app.pid, None)''')
source = source.replace("focus=focus,", "reveal=reveal, revealed=revealed, focus=focus,")
(stage / "recovery.py").write_text(source)
