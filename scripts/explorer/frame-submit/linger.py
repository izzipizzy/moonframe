"""Guest diagnostic. Keep both apps alive two extra seconds after the settled trace."""
from pathlib import Path
import subprocess

from frames import order, replace


if __name__ == "__main__":
    if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
        raise SystemExit("Dedicated guest required")
    code = replace(Path("capture.py").read_text(),
        ("                        capture(row, app, observer)", """                        capture(row, app, observer)
                        time.sleep(2)
                        row["linger_end"] = anchor()"""))
    with Path("long_trial.py").open("x") as stream:
        stream.write(code)
    from long_trial import trial
    for host, stripe in order(-1):
        trial(-2, host, 0, stripe)
