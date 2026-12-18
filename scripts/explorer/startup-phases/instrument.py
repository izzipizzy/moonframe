"""Patch only the disposable 3315d225 archive. No dependencies or lockfile changes."""
from pathlib import Path
import sys

root = Path(sys.argv[1]).resolve()
if root == Path.cwd() or not (root / "crates").is_dir():
    raise SystemExit("Pass a private source archive")


def splice(file, old, new):
    path = root / "crates" / file
    text = path.read_text()
    if text.count(old) != 1:
        raise ValueError((path, old))
    path.write_text(text.replace(old, new))


def stamp(name):
    return f'eprintln!("startup {{}} {name}", std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_micros());'


def before(file, labels):
    for label, needle in labels.items():
        splice(file, needle, stamp(label) + "\n" + needle)


before("moonframe-app/examples/window_agent.rs", {
    "main": "let (permission, title) = match",
    "launch": "app.window_agent(agent).run()",
})
splice("moonframe-core/src/workspace/load.rs", "self.reload_stages(|_| {});",
       stamp("reload") + '\nself.reload_stages(|phase| eprintln!("startup {} {}", '
       'std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_micros(), phase));\n' + stamp("loaded"))
before("moonframe-core/src/workspace/load.rs", {"scopes": "self.demos_stale = !self.demos_shown;"})
before("moonframe/src/cli.rs", {
    "dock": "crate::dock::set_name(&crate::title());",
    "platform": "let application =\n        gpui_kit::application()",
    "run": "application.run(move |cx| {",
    "callback": "crate::app::list_fonts_ahead(cx);",
    "kit": "gpui_kit::init(cx);",
    "menus": "crate::actions::bind_keys(cx);",
    "backends": "let backends = Arc::new(if crate::variants::running()",
    "workspace": "let mut workspace = crate::capabilities::open_for_window(",
    "providers": "crate::app::Hub::install(",
    "bounds": "let placement = placement.filter(",
    "window": "crate::opening::window(",
    "content": "if panel {\n                    crate::panel::attach(window, cx);",
    "root": "cx.new(|cx| Root::new(view, window, cx))",
})
before("moonframe-rune/src/launch.rs", {
    "backends": "let backends = Arc::new(Backends::for_app(&namespace));",
    "workspace": "let mut ui = Ui::open(folders.roots(), store);",
    "configured": "self.configure_capture(&mut ui);",
    "dock": "crate::dock::set_name(title);",
    "app": "let mut app = App::new(AppSpec {",
    "run": "app.args(given.rest)",
    "ready": "if let Err(problem) = crate::dock::set_icon(icon.as_deref())",
})
rune = "moonframe-rune/src/lib.rs"
before(rune, {
    "icons": "icons::load_app_folders(workspace.roots());",
    "state": 'workspace.set_host("renderer", Data::from("rune"));',
    "setup": "ui.images = Some(ImageCache::new(Arc::clone(&waker)));",
    "watch": "ui.watching = watch::watching(ui, Arc::clone(&waker));",
    "setup_end": "ui.settle = capture_delay();",
})
splice(rune, "let mut workspace = Workspace::open_with_capabilities(roots, true, store, compiled());",
       '''let mut workspace = if std::env::var_os("MF_DEFER_DEMOS").is_some() {
           Workspace::open_for_window(roots, true, store, compiled())
       } else {
           Workspace::open_with_capabilities(roots, true, store, compiled())
       };''')
