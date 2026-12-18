"""Only in the private project. Compare the same binary with the candidate opted in or out."""
from pathlib import Path
import sys

work = Path(sys.argv[1]).resolve()
root = work / "project/crates/moonframe-rune/src"
if not (work / "trace").is_file() or not root.resolve().is_relative_to(work):
    raise SystemExit("expected private trace build")


def edit(name, old, new):
    path = root / name
    src = path.read_text()
    if src.count(old) != 1:
        raise ValueError(name)
    path.write_text(src.replace(old, new))


edit("windows.rs", """    pub(crate) fn changed_workspace(&self) {
        let generation""", """    pub(crate) fn changed_workspace(&self) {
        self.notify_workspace(false);
    }

    pub(crate) fn notify_workspace(&self, skip_main: bool) {
        let generation""")
edit("windows.rs", """        self.seen.set(generation);
        for handle in self.shared.handles.borrow().iter() {""", """        self.seen.set(generation);
        // add() stores the main handle first. Keep every sibling notification.
        for handle in self.shared.handles.borrow().iter().skip(usize::from(skip_main)) {""")
edit("lib.rs", "    pub(crate) touched: Cell<bool>,",
     "    skip_self: bool,\n    pub(crate) touched: Cell<bool>,")
edit("lib.rs", "            touched: Cell::new(false),",
     '            skip_self: std::env::var_os("MF_SKIP_MAIN").is_some(),\n            touched: Cell::new(false),')
edit("lib.rs", "fn polled(ui: &mut Ui, tx: &mut Tx) -> bool {", """fn polled(ui: &mut Ui, tx: &mut Tx) -> bool {
    let prior = ui.touched.take();
    let outgoing = prior && ui.workspace().has_outgoing();""")
edit("lib.rs", """    if ui.touched.take() {
        ui.changed_workspace();""", """    let during = ui.touched.take();
    if prior || during {
        let eligible = ui.is_main() && prior && !during && !changed && !outgoing
            && !ui.workspace().has_outgoing();
        let skip = ui.skip_self && eligible;
        eprintln!("mf_rule {} {} {} {}", prior as u8, during as u8, eligible as u8, skip as u8);
        ui.notify_workspace(skip);""")
