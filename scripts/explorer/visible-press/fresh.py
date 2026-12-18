"""Guest only. Add a fresh-handle check to the previously compiled script."""
from pathlib import Path
import subprocess

if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
    raise SystemExit(2)
path = Path("main.swift")
text = path.read_text()
mark = '            try press(first,"visible-again")'
assert text.count(mark) == 1
text = text.replace("pause(1.6)\n        status", "pause(6.5)\n        status")
text = text.replace("for _ in 0..<25", "for _ in 0..<42")
path.write_text(text.replace(mark, '''            let enabled = try buttons("enabled-again")
            let fresh = try item(enabled, "First")
            log("enabled-id",["same":CFEqual(fresh.node,first.node)])
            try inspect(feed,enabled,"enabled-hit")
            try press(first,"visible-again")
            try press(fresh,"fresh-enabled")
            try click(fresh,20,"fresh-pointer")'''))
