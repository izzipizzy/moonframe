"""Add event-only diagnostics in private renderer copies. Never record inserted text."""
from pathlib import Path
import sys

base = Path(sys.argv[1])
engine = sys.argv[2]

def edit(path, before, after):
    text = path.read_text()
    assert text.count(before) == 1, before
    path.write_text(text.replace(before, after))

def trace(name, arg="0"):
    return ('eprintln!("MF_NATIVE {} ' + name + ' {:?}", std::time::SystemTime::now()'
            '.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_micros(), ' + arg + ');')

if engine == "rune":
    root = base / "rune/crates/rune/src"
    events = root / "window/events.rs"
    start = "WindowEvent::Ime(ime) => {"
    edit(events, start, start + """
                match &ime {
                    WIme::Preedit(s, cur) => { """ + trace("preedit", "(s.len(), cur)") + """ }
                    WIme::Commit(s) => { """ + trace("commit", "s.len()") + """ }
                    WIme::Enabled => { """ + trace("enabled") + """ }
                    WIme::Disabled => { """ + trace("disabled") + """ }
                }""")
    start = "WindowEvent::KeyboardInput { event, is_synthetic: false, .. } => {"
    edit(events, start, start + """
                if matches!(event.physical_key, winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::Enter)) {
                    """ + trace("return-window", "event.state") + """
                }""")
    start = "if matches!(ev.key, crate::Key::Enter | crate::Key::Escape) && self.composing() { return true; }"
    edit(root / "runtime/input/keys.rs", start,
         "if matches!(ev.key, crate::Key::Enter) { " + trace("return-composing", "self.composing()") + " }\n        " + start)

elif engine == "gpui":
    win = base / "mac/src/window.rs"
    start = """            let is_composing =
                with_input_handler(this, |input_handler| input_handler.marked_text_range())
                    .flatten()
                    .is_some();"""
    edit(win, start, """            let range =
                with_input_handler(this, |input_handler| input_handler.marked_text_range()).flatten();
            let is_composing = range.is_some();
            let probe_return = key_down_event.keystroke.key == "enter";
            if probe_return { """ + trace("return-marked", "range") + """ }""")
    start = "                window_state.as_ref().lock().keystroke_for_do_command.take();"
    edit(win, start, "                if probe_return { " + trace("return-context", "handled == Bool::YES") + " }\n" + start)
    start = "        let handled = (callback)(PlatformInput::KeyDown(KeyDownEvent {\n            keystroke,"
    edit(win, start, '        if keystroke.key == "enter" { ' + trace("return-command") + " }\n" + start)
    for marker, name in [
        ("input_handler.replace_text_in_range(replacement_range, text)", "insert"),
        ("input_handler.replace_and_mark_text_in_range(replacement_range, text, selected_range)", "mark"),
    ]:
        edit(win, marker, marker + ";\n            " + trace(name, "(text.encode_utf16().count(), input_handler.marked_text_range())"))
    start = "extern \"C\" fn unmark_text(this: &AnyObject, _: Sel) {"
    edit(win, start, start + "\n    " + trace("unmark"))
else:
    raise ValueError(engine)
