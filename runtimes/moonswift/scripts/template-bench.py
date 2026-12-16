"""Compare the same Luau row builder in Workspace and as a typed template."""
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

binary = Path(sys.argv[1]).resolve()
runs = int(sys.argv[2])
command = [binary]
if len(sys.argv) == 5:
    command = ["xcrun", "simctl", "spawn", sys.argv[3], Path(sys.argv[4]).resolve()]
modes = subprocess.check_output([*command, "--list-modes"], text=True).splitlines()
if not modes or len(set(modes)) != len(modes):
    sys.exit("Expected a nonempty list of unique inbox benchmark modes")
samples = {mode: [] for mode in modes}
source = Path("Packages/MoonKit/Examples/Inbox/main.luau").read_text()
with tempfile.TemporaryDirectory(dir=binary.parent) as directory:
    folder = Path(directory)
    (folder / "main.luau").write_text(source.split("return mod {")[0] + """
return mod {
    view = function()
        return ui.list {
            count = 80,
            row = function(item) return row(item.unread, item.sender, item.subject) end,
        }
    end,
}
""")
    (folder / "inbox.luau").write_text(source)
    subprocess.run([binary, folder / "generated.plan"], check=True)
    subprocess.run([*command, "cold", folder], stdout=subprocess.DEVNULL, check=True)
    for trial in range(runs):
        for mode in modes:
            if mode == "cold":
                (folder / "inbox.plan").unlink()
            result = subprocess.check_output([*command, mode, folder], text=True)
            samples[mode].append(list(map(float, result.split())))
        modes.append(modes.pop(0))

print(f"80 rows, medians in ms over {runs} fresh processes per mode")
print("mode          prefetch    setup     rows     list     full")
for mode, values in samples.items():
    print(f"{mode:12}", " ".join(f"{statistics.median(col):8.4f}" for col in zip(*values)))
