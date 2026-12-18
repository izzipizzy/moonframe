"""Prepare an isolated core crate in a scratch workspace with the actual toolbox."""
from pathlib import Path
import shutil
import subprocess
import sys

root = Path.cwd()
dest = Path(sys.argv[1]).resolve()
dest.mkdir(parents=True, exist_ok=False)
here = Path(__file__).resolve().parent
for name in ("Cargo.toml", "Cargo.lock"):
    shutil.copy(root / name, dest)
(dest / "examples").symlink_to(root / "examples", target_is_directory=True)
(dest / "types").symlink_to(root / "types", target_is_directory=True)
(dest / "crates").mkdir()
core = dest / "crates/moonframe-core"
for crate in (root / "crates").iterdir():
    if crate.name == core.name:
        original = subprocess.check_output(["git", "archive", "3315d225", "crates/moonframe-core"])
        subprocess.run(["tar", "-xf", "-"], cwd=dest, input=original, check=True)
    else:
        (dest / "crates" / crate.name).symlink_to(crate, target_is_directory=True)
shutil.copy(here / "probe.rs", core / "examples/catalogue_cost.rs")
shutil.copytree("app/components", dest / "toolbox/components")
shutil.copy("app/style.luau", dest / "toolbox")
(dest / "minimal").mkdir()
shutil.copy("scripts/explorer/startup-phases/minimal.luau", dest / "minimal/main.luau")

# Freeze the core before watcher preparation changed the cache and loader.
# Only apply the core portion of the measured overlay in this private copy.
overlay = (here.parent / "raw/launch-memory/combined.patch").read_bytes()
changes, marker, _ = overlay.partition(b"--- a/crates/moonframe-rune/")
if not marker:
    raise ValueError("missing end of core overlay")
(core / "src/component").mkdir(exist_ok=True)
subprocess.run(["patch", "-s", "-p4"], cwd=core / "src", check=True, input=changes)

if any(flag in sys.argv for flag in ("--control", "--profile", "--trial")):
    subprocess.run(["patch", "-s", "-p0", "-i", here / "control.patch"],
                   cwd=core / "src", check=True)


def replace(file, old, new):
    path = core / "src" / file
    text = path.read_text()
    assert text.count(old) == 1, (file, old)
    path.write_text(text.replace(old, new))

# Same two clock reads in both arms. Emit after the timed interval.
replace("workspace/load.rs", 'mark("sources");',
        'mark("sources"); let catalogue_start = Instant::now();')
replace("workspace/load.rs", 'mark("catalogue");',
        'println!("catalogue,{}", catalogue_start.elapsed().as_nanos()); mark("catalogue");')

if "--profile" in sys.argv:
    # Partition describe on the serial control. Count compilation inside
    # library.load separately. It can include transitive imports.
    file = "component.rs"
    replace(file, "let meter = Meter::default();", """
    let begin = std::time::Instant::now();
    let meter = Meter::default();""")
    replace(file, "let table = library.load(&lua, name)?;", """
    let opened = std::time::Instant::now();
    vm::COMPILE_NS.set(0);
    let table = library.load(&lua, name)?;
    let loaded = std::time::Instant::now();
    let compile_ns = vm::COMPILE_NS.get();""")
    replace(file, "meter.reset();", "let parsed = std::time::Instant::now(); meter.reset();")
    replace(file, "\n    Ok((about, preview))", """
    let built = std::time::Instant::now();
    PHASES.with_borrow_mut(|p| {
        p[0] += (opened - begin).as_nanos();
        p[1] += (loaded - opened).as_nanos() - compile_ns;
        p[2] += compile_ns;
        p[3] += (parsed - loaded).as_nanos();
        p[4] += (built - parsed).as_nanos();
    });
    Ok((about, preview))""")
    replace(file, "struct About {", """
thread_local! {
    pub(crate) static PHASES: std::cell::RefCell<[u128; 5]> = const { std::cell::RefCell::new([0; 5]) };
}
struct About {""")
    replace("vm.rs", "type BytecodeCache =", """
thread_local! {pub(crate) static COMPILE_NS: Cell<u128> = const { Cell::new(0) };}
type BytecodeCache =""")
    replace("vm.rs", "let bytecode: Rc<[u8]> = compiler().compile(source).ok()?.into();", """
        let started = std::time::Instant::now();
        let bytecode: Rc<[u8]> = compiler().compile(source).ok()?.into();
        COMPILE_NS.set(COMPILE_NS.get() + started.elapsed().as_nanos());""")
    replace("workspace/load.rs", 'mark("catalogue");', """
        let [vm, load, compile, meta, preview] = crate::component::PHASES.take();
        println!("phases,{vm},{load},{compile},{meta},{preview}");
        mark("catalogue");""")

# Exploratory scheduler only. Worker cache entries die at thread exit.
if "--trial" in sys.argv:
    subprocess.run(["patch", "-s", "-p0", "-i", here / "trial.patch"],
                   cwd=core / "src", check=True)
