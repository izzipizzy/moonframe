"""Link the regression cases against the same artifacts as the Rune guest example."""
from pathlib import Path
import json
import os
import subprocess
import sys

base = Path(sys.argv[1])
source = Path(__file__).with_name("press.rs")
search = set()
libs = []
for line in (base / "artifacts.jsonl").read_text().splitlines():
    message = json.loads(line)
    if message["reason"] == "compiler-artifact":
        for file in message["filenames"]:
            if file.endswith((".rlib",".dylib",".so")):
                search.add("dependency=" + str(Path(file).parent))
            if message["target"]["name"] == "rune" and file.endswith(".rlib"):
                libs.append(file)
    if message["reason"] == "build-script-executed":
        search.update(message["linked_paths"])
rune, = libs
command = ["rustc","--edition=2024","--test",str(source),"-o",str(base / "press"),
           "--extern","rune=" + rune,"-Clinker=" + str(Path("scripts/explorer/presentation/clang").resolve())]
for item in sorted(search):
    command.extend(["-L",item])
subprocess.run(command,check=True)
