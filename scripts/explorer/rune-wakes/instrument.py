"""Apply trace-only edits to a private, pinned Rune checkout."""
from pathlib import Path
import sys

work = Path(sys.argv[1]).resolve()
src = work / "upstream/crates/rune/src"
if not (work / "local.toml").exists() or not src.resolve().is_relative_to(work):
    raise ValueError("private checkout required")


def edit(path, anchor, replacement):
    file = src / path
    data = file.read_text()
    if data.count(anchor) != 1:
        raise ValueError((path, anchor))
    file.write_text(data.replace(anchor, replacement))


edit("lib.rs", "mod a11y;", r'''macro_rules! stamp {
    ($name:expr $(, $v:expr)*) => {{
        let ns = crate::frame::host_clock::now_ns();
        let line = format!("mf_wake {} {} {:?}\n", ns, $name, &[$($v as u64),*] as &[u64]);
        let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
    }};
}
mod a11y;''')
edit("window/win.rs", "    pub(super) presented: Option<Presented>,",
     "    pub(super) probe: Option<Presented>,\n    pub(super) presented: Option<Presented>,")
edit("window/create.rs", "            presented: None,", "            probe: None,\n            presented: None,")
edit("window/events.rs", "        // The display tick a timer", """        stamp!("wake", match &event {
            WakeEvent::App(_) => 1, WakeEvent::DisplayTick(_) => 2, WakeEvent::Live(_) => 3,
            WakeEvent::A11y(_) => 4, WakeEvent::Turn => 5, _ => 6
        });
        // The display tick a timer""")
edit("window/events.rs", "        self.a11y_window_event(&event);", """        stamp!("event", match &event {
            WindowEvent::RedrawRequested => 1, WindowEvent::MouseInput { .. } => 2,
            WindowEvent::CursorMoved { .. } => 3, WindowEvent::Focused(_) => 4, _ => 5
        });
        self.a11y_window_event(&event);""")
edit("window/lifecycle.rs", "        if !polled && !framed", """        stamp!("drain", wake, quiet, changed, framed, had_updates);
        if !polled && !framed""")
edit("window/draw.rs", "        let launcher = self.launcher();", """        stamp!("draw", self.idle, resizing);
        let launcher = self.launcher();""")
edit("window/draw.rs", "        renderer.upload_images(", """        let same = l.probe.as_ref().is_some_and(|p| p.same(rt, &l.config));
        stamp!("image", same, quiet, animating, rt.instances.len());
        Presented::record(&mut l.probe, rt, &l.config, self.comp.is_some());
        renderer.upload_images(""")
edit("window/draw.rs", "        renderer.submit(&gpu.queue, enc);", """        stamp!("submit", 0);
        renderer.submit(&gpu.queue, enc);""")
edit("window/draw.rs", "        crate::render::gpu_events::presented();", """        stamp!("returned", 0);
        crate::render::gpu_events::presented();""")
edit("window/presented.rs", "        if idle && rests", """        stamp!("settle", idle, moving, rt.stale(), rt.live_pending(), rt.window_frame.is_some(),
            super::timer_wants_frame(rt, next_tick));
        if idle && rests""")
edit("runtime/commit/watch.rs", "fn commit_for(&mut self, tx: &Tx, why: u16) {",
     'fn commit_for(&mut self, tx: &Tx, why: u16) {\n        stamp!("commit", why);')
edit("runtime/frame.rs", "        self.wake_deadlines.drain(..due);", """        stamp!("step", due, polled, live_woke, self.dirty, self.queue.len(), self.relayout);
        self.wake_deadlines.drain(..due);""")
edit("runtime/frame.rs", "        self.idle_frame_ends();", """        stamp!("step_end", self.animating, self.anim_sources, self.queue.len(), self.dirty,
            self.pending.frame_work(), self.patch_pending(), self.relayout, self.wake_deadlines.len());
        self.idle_frame_ends();""")
edit("runtime/input/action.rs", "        let ran = self.dispatch_action(action, tx);", """        let ran = self.dispatch_action(action, tx);
        stamp!(name, ran);""")
for expr, tag in (("self.build()", "build"), ("self.write_drawn_rects()", "rects"),
                  ("self.report_visible_rows()", "rows"), ("self.report_drawn() | self.report_visible()", "reports")):
    file = src / "runtime/frame.rs"
    original = "animating |= " + expr + ";"
    text = file.read_text()
    if original not in text:
        raise ValueError(expr)
    file.write_text(text.replace(original, 'animating |= { let a = '+expr+'; if a { stamp!("'+tag+'", 1); } a };'))
