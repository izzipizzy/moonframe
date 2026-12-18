"""Instrument a private copy of the pinned, already patched Rune candidate."""
from pathlib import Path
import re
import sys

root = Path(sys.argv[1]).resolve()
if root.name != "perf" or not (root / "local.toml").exists():
    raise ValueError("private perf stage required")
runtime = root / "upstream/crates/rune/src/runtime"
action = runtime / "input/action.rs"
source = action.read_text()
enum = source.split("pub(super) enum Action {", 1)[1].split("\n}", 1)[0]
variants = re.findall(r"^    ([A-Z]\w*)(.*)$", enum, re.M)
arms = []
for name, fields in variants:
    pattern = "(..)" if fields.startswith("(") else " { .. }" if "{" in fields else ""
    if name == "Press":
        arms.append('            Action::Press(_, crate::PointerButton::Primary) => "PressPrimary",')
    if name == "HoverChange":
        arms.append('            Action::HoverChange(_, true) => "HoverEnter",')
        arms.append('            Action::HoverChange(_, false) => "HoverLeave",')
        continue
    arms.append(f'            Action::{name}{pattern} => "{name}",')
method = """
impl Action {
    fn probe_name(&self) -> &'static str {
        match self {
""" + "\n".join(arms) + """
        }
    }
}

impl ActionQueue {
    pub(super) fn probe_order(&self) -> String {
        let first = self.0.first().and_then(|entry| entry.at);
        self.0.iter().map(|entry| {
            let stamp = if entry.at.is_none() { 'N' } else if entry.at == first { 'S' } else { 'D' };
            format!("{}:{stamp}", entry.action.probe_name())
        }).collect::<Vec<_>>().join(",")
    }
}
"""
needle = "    pub(super) fn run_action(&mut self, action: Action, tx: &mut Tx) -> bool {"
if source.count(needle) != 1 or "fn probe_name(" in source:
    raise ValueError("unexpected action source")
source = source.replace(needle, needle + r'''
        let _ = std::io::Write::write_all(&mut std::io::stderr(),
            format!("action {} {}\n", std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_micros(), action.probe_name()).as_bytes());''')
action.write_text(source + method)
frame = runtime / "frame.rs"
source = frame.read_text()
line, = [s for s in source.splitlines() if 'eprintln!("drain {} guard {}"' in s]
args = line.split('guard {}", ', 1)[1].removesuffix(");")
logged = r'''        let _ = std::io::Write::write_all(&mut std::io::stderr(),
            format!("drain {} guard {} order [{}]\n", ''' + args + ', self.queue.probe_order()).as_bytes());'
frame.write_text(source.replace(line, logged))
