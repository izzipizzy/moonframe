"""Add the same pacing and press observations to each private Rune copy."""
from pathlib import Path
import sys

root = Path(sys.argv[1]).resolve()
if root.name != "upstream" or not (root.parent / "local.toml").exists():
    raise ValueError("private workspace required")
src = root / "crates/rune/src"


def edit(name, old, new):
    path = src / name
    text = path.read_text()
    if text.count(old) != 1:
        raise ValueError((name, old))
    path.write_text(text.replace(old, new))


def emit(kind, value="0"):
    return ('eprintln!("drain {} ' + kind + ' {}", std::time::UNIX_EPOCH.elapsed()'
            '.unwrap_or_default().as_micros(), ' + value + ');')


if sys.argv[2] == "base":
    link = "platform/display_link.rs"
    edit(link, "        if !self.start() { return Opportunity::Now; }",
         "        let stopped = !self.running;\n        if !self.start() { return Opportunity::Now; }")
    edit(link, "        match next {\n            Opportunity::Tick(target) => self.last_target",
         "        " + emit("pace", "10 * u8::from(stopped) + match next { Opportunity::Wait => 0, Opportunity::Now => 1, Opportunity::Tick(_) => 2 }")
         + "\n        match next {\n            Opportunity::Tick(target) => self.last_target")
    needle = "            Action::Press(path, button) => {"
    edit("runtime/input/action.rs", needle, needle + "\n                " + emit("press"))
else:
    needle = "        if self.queue.len() != 1 || !matches!(self.queue.iter().next(), Some(Action::Press(_, crate::PointerButton::Primary)))"
    # Flags, low to high. All reads precede the actual eligibility check.
    checks = [
        "self.tracing()", "crate::tooling::interaction::on()", "self.animating",
        "!self.can_advance_poll()", "self.needs_commit()", "self.relayout",
        "self.pointer_captured()", "self.playground.is_some()", "self.live_pending()",
        "!matches!(self.queue.iter().next(), Some(Action::Press(_, crate::PointerButton::Primary)))",
        "!self.surfaces.is_empty()", "self.loop_wake.is_some()", "!self.hover_pending.is_empty()",
        "self.tooltip_waiting()", "self.settle", "self.window_frame.is_some()",
    ]
    flags = " + ".join(f"({test}) as usize * {1 << i}" for i, test in enumerate(checks))
    edit("runtime/frame.rs", needle, "        " + emit("guard", "self.queue.len() * 65536 + " + flags) + "\n" + needle)
    needle = "        // The next admitted frame owns latching, wake scheduling, motion and commit."
    edit("runtime/frame.rs", needle, "        " + emit("early") + "\n" + needle)

