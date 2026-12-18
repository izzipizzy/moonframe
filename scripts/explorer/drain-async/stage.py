"""Stage in a fresh private target directory. No rebuilding Moonframe."""
import hashlib
from pathlib import Path
import shutil
import subprocess

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
DEST = Path("target/async16/guest")


def main():
    recipe = (ROOT / "drain-window/observer.sh").read_text()
    assert recipe.count("target/window16/guest") == 1
    subprocess.run(["/bin/bash"], input=recipe.replace("target/window16/guest", str(DEST)),
                   text=True, check=True)
    hashes = {name: digest for digest, name in (line.split(maxsplit=1) for line in
              (ROOT / "raw/drain-window/guest.sha256").read_text().splitlines())}
    for arm in ("base", "candidate"):
        shutil.copy2(Path("target/window16") / arm, DEST / f"rune-{arm}-parallel")
    driver = DEST / "run_window.py"
    for path in (driver, DEST / "Observe.m", DEST / "gesture.swift", *DEST.glob("rune-*")):
        if hashlib.sha256(path.read_bytes()).hexdigest() != hashes[path.name]:
            raise ValueError(path)
    code = driver.read_text()
    for key, insert in [
        ('env["RUNE_PERF"]', '''env["MF_SEARCH_TRACE"] = str(Path(state) / "search.jsonl")
            '''),
        ('print(json.dumps(row,', '''path = Path(state) / "search.jsonl"
            row["worker"] = [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []
            '''),
    ]:
        if code.count(key) != 1:
            raise ValueError(key)
        code = code.replace(key, insert + key)
    driver.write_text(code)
    provider = DEST / "app/providers/searcher"
    provider.mkdir(parents=True)
    shutil.copyfile(HERE / "provider.toml.txt", provider / "provider.toml")
    shutil.copyfile(HERE / "worker.py", provider / "worker.py")
    shutil.copyfile(HERE / "main.luau", DEST / "app/main.luau")


if __name__ == "__main__":
    main()
