from pathlib import Path
import shutil
import sys

here = Path(__file__).resolve().parent
base = Path(sys.argv[1]).resolve()
for engine, subdir in [("gpui", "moonframe/src/e2e"), ("rune", "moonframe-rune/src/tests")]:
    if engine != sys.argv[2]:
        continue
    dest = base / "moon/crates" / subdir
    shutil.copy(here / "composition.luau", dest)
    with (dest / "guard_visibility.rs").open("a") as f:
        f.write("\n" + (here / (engine + ".rs")).read_text())
if sys.argv[2] == "gpui":
    with (base / "gpui/src/window.rs").open("a") as f:
        f.write("""
impl Window {
    /// Exercise the same focused handler the platform would receive.
    pub fn take_probe_handler(&mut self) -> crate::PlatformInputHandler {
        self.platform_window.take_input_handler().expect("focused input")
    }
    /// Restore after composition callbacks.
    pub fn restore_probe_handler(&mut self, handler: crate::PlatformInputHandler) {
        self.platform_window.set_input_handler(handler);
    }
}
""")
if sys.argv[2] == "rune":
    with (base / "rune/crates/rune/src/runtime/input/keys.rs").open("a") as f:
        f.write("""
impl<S: 'static> Runtime<S> {
    pub fn probe_preedit(&mut self) -> Option<(String, Option<(usize, usize)>)> {
        match self.focused_input()?.access.clone() {
            Some(access) => access(states!(self)).preedit.clone(),
            None => self.focused_input()?.edit.preedit.clone(),
        }
    }
}
""")
