"""Make one isolated release tree, changing only the guard selection."""
import hashlib
from pathlib import Path
import shutil
import sys

ROOT = Path(__file__).resolve().parents[3]
COLLECT = "crates/moonframe-core/src/workspace/capture/collect.rs"
ORIGINAL = "    Budget(MAX_BYTES).node(view)"
SELECT = '''    #[cfg(test)]
    return Budget(MAX_BYTES).node(view);
    #[cfg(not(test))]
    {
    use std::fmt::Write as _;
    static MODE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let baseline = MODE.get_or_init(|| {
        let mode = std::env::var("MF_CAPTURE_BUDGET").expect("specify budget");
        assert!(matches!(mode.as_str(), "baseline" | "optimized"));
        assert!(!cfg!(debug_assertions));
        eprintln!("capture_release guard={mode} debug_assertions=false");
        mode == "baseline"
    });
    if *baseline {
        write!(Budget(MAX_BYTES), "{view:?}").map_err(|_| CaptureError::Limit)
    } else {
        Budget(MAX_BYTES).node(view)
    }
    }'''


def instrument(source):
    assert source.count(ORIGINAL) == 1
    return source.replace(ORIGINAL, SELECT)


def main():
    destination = Path(sys.argv[1]).resolve()
    destination.mkdir(parents=True, exist_ok=True)
    if (destination / "crates").exists() or destination.is_relative_to(ROOT):
        raise SystemExit("use a new temporary directory outside the checkout")
    for path in ROOT.iterdir():
        if path.name in ("crates", "target", ".git"):
            continue
        if path.name in ("Cargo.toml", "Cargo.lock"):
            shutil.copyfile(path, destination / path.name)
        elif (path.is_dir() and not path.name.startswith(".")) or path.name in (".cargo", ".claude", "rust-toolchain.toml"):
            (destination / path.name).symlink_to(path)
    (destination / "crates").mkdir()
    for path in (ROOT / "crates").iterdir():
        target = destination / "crates" / path.name
        if path.name == "moonframe-core":
            shutil.copytree(path, target)
        else:
            target.symlink_to(path)
    output = destination / COLLECT
    output.write_text(instrument((ROOT / COLLECT).read_text()))
    print("scratch guard SHA-256", hashlib.sha256(output.read_bytes()).hexdigest())


if __name__ == "__main__":
    main()
