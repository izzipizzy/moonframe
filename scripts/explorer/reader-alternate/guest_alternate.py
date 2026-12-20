"""Re-use the guest lifecycle, transfer checks and restoration from reader-hosts."""
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "reader-hosts"))
from guest import start, deploy, launch, finish, execute

if __name__ == "__main__":
    work = Path(sys.argv[1])
    action = sys.argv[2]
    if action == "start":
        for marker in ("perf.release", "live.go"):
            source = work.parent / marker
            if not source.exists():
                raise SystemExit("missing " + marker)
            if not (work / marker).exists():
                (work / marker).symlink_to(source.resolve())
        start(work)
    elif action == "deploy":
        deploy(work)
    elif action in ("pilot", "first", "second"):
        if action != "pilot" and not (work.parent / "native.final").exists():
            raise SystemExit("missing native.final")
        launch(work, action)
    elif action == "finish":
        if (work / "folder").exists() and not (work / "clean").exists():
            # Remove our two binaries only after checking the full payload.
            print(execute(work, """
if test -f prior; then ./session restore; rm prior; fi
if test -f payload.sha256; then shasum -a 256 -c payload.sha256; fi
rm -f gpui rune payload.sha256
"""))
        finish(work)
        (work.parent / "live.release").touch()
    else:
        raise SystemExit("unexpected guest step")
