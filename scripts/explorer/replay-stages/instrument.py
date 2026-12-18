"""Scratch-only clocks for the real worker. Apply after the clean candidate."""
from pathlib import Path
import sys
from stage import ROOT, JOB, PROV, REPLAY

MODULE = "crates/moonframe-core/src/module.rs"
VM = "crates/moonframe-core/src/vm.rs"
PARALLEL = JOB[:-3] + "/parallel.rs"
INSTRUMENTED = [MODULE, VM, JOB, PROV, REPLAY, PARALLEL]


def probes(files):
    files = files.copy()

    def swap(path, old, new):
        assert files[path].count(old) == 1, (path, old)
        files[path] = files[path].replace(old, new)

    files[MODULE] += """
thread_local! {
    pub(crate) static CLOCKS: std::cell::Cell<[u128; 5]> = const { std::cell::Cell::new([0; 5]) };
}
pub(crate) fn clock(slot: usize, elapsed: u128) {
    let mut data = CLOCKS.get();
    data[slot] += elapsed;
    CLOCKS.set(data);
}
"""
    swap(VM, "if let Some((source, bytecode)) = cache.get_key_value(source) {",
         """if let Some((source, bytecode)) = cache.get_key_value(source) {
            crate::module::clock(3, 1);""")
    swap(VM, "let bytecode: Arc<[u8]> = compiler().compile(source).ok()?.into();",
         """crate::module::clock(4, 1);
        let bytecode: Arc<[u8]> = compiler().compile(source).ok()?.into();""")
    swap(MODULE, "let previous = previous.map(|view| (view, checked));\n        let tree = self.run_view(app)?;\n        // A list",
         """let previous = previous.map(|view| (view, checked));
        let t = std::time::Instant::now();
        let tree = self.run_view(app)?;
        clock(1, t.elapsed().as_nanos());
        let t = std::time::Instant::now();
        // A list""")
    swap(MODULE, "self.checked = read.checked;", """clock(2, t.elapsed().as_nanos());
        self.checked = read.checked;""")
    swap(REPLAY, "let mut module = Module::replay", """let t = std::time::Instant::now();
        let mut module = Module::replay""")
    swap(REPLAY, "let (view, problems, reads) = module", """crate::module::clock(0,t.elapsed().as_nanos());
        let (view, problems, reads) = module""")
    swap(JOB, "let app = Rc::new(self.app);", """use crate::module::CLOCKS;
        CLOCKS.set([0;5]);
        let t = std::time::Instant::now();
        let app = Rc::new(self.app);""")
    swap(JOB, "let mut candidate = Module::replay(", """let baseline = t.elapsed().as_nanos();
        let a = CLOCKS.replace([0; 5]);
        let t = std::time::Instant::now();
        let mut candidate = Module::replay(""")
    swap(JOB, "let (view, problems, reads) = candidate", """crate::module::clock(0,t.elapsed().as_nanos());
        let (view, problems, reads) = candidate""")
    swap(JOB, "Ok((original, view))", """drop(candidate);
        let changed = t.elapsed().as_nanos();
        let b = CLOCKS.get();
        eprintln!("draw_stage {} {:?} {baseline} {a:?} {changed} {b:?}", self.owner, std::thread::current().id());
        Ok((original, view))""")
    swap(PARALLEL, "if draws.len() < 4", """let mode = std::env::var("MF_REPLAY").unwrap();
    assert!(!cfg!(debug_assertions));
    assert!(matches!(mode.as_str(), "serial" | "paired"));
    eprintln!("replay_mode {mode} release");
    if mode == "serial" || draws.len() < 4""")
    swap(PROV, "let pairs = self.replay.run()?;", """let t = std::time::Instant::now();
        let pairs = self.replay.run()?;
        let pair_time = t.elapsed().as_nanos();
        let t = std::time::Instant::now();
        let mut predicate = 0;""")
    swap(PROV, "check(index, old, &new)?;", """let p = std::time::Instant::now();
            check(index, old, &new)?;
            predicate += p.elapsed().as_nanos();""")
    swap(PROV, "Ok(CheckedComponent {", """let total = t.elapsed().as_nanos();
        eprintln!("predicate_stage {pair_time} {predicate} {total}");
        Ok(CheckedComponent {""")
    return files


if __name__ == "__main__":
    dest = Path(sys.argv[1]).resolve()
    assert not dest.is_relative_to(ROOT)
    for path, data in probes({k: (dest / k).read_text() for k in INSTRUMENTED}).items():
        assert (dest / path).resolve().is_relative_to(dest)
        (dest / path).write_text(data)
