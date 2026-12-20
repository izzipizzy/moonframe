"""Generate a standalone GPUI regression patch and stage a scratch build with the prior bound candidate."""
from pathlib import Path
import difflib
import hashlib
import shutil
import subprocess
import sys
import tempfile

here = Path(__file__).resolve().parent
prior, out = [Path(p).resolve() for p in sys.argv[1:]]
gp, = (Path.home() / ".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")
src = "src/elements/div.rs"
test = "src/elements/div/lifecycle.rs"
before = """                if let Some(element_state) = element_state.as_ref()
                    && cx.has_active_drag()"""
after = """                // A release belongs to a continuous press. If a frame removes
                // all click and drag bindings, a later binding on the same ID
                // must not inherit the pending key or mouse down.
                if let Some(state) = element_state.as_mut()
                    && state.pending_keyboard_down.is_some()
                    && self.click_listeners.is_empty()
                    && self.aux_click_listeners.is_empty()
                    && self.drag_listener.is_none()
                {
                    state.pending_keyboard_down = None;
                    state.pending_mouse_down = None;
                }

""" + before


def change(data):
    assert data.count(before) == 1
    return data.replace(before, after) + "\n#[cfg(test)]\nmod lifecycle;\n"


def patch(path, old, new):
    return "".join(difflib.unified_diff(old.splitlines(True), new.splitlines(True),
                                         "a/" + path if old else "/dev/null", "b/" + path))


old = (gp / src).read_text()
suite = (here / "lifecycle.rs").read_text()
diff = patch(src, old, change(old)) + patch(test, "", suite)
out.mkdir(exist_ok=True)
(out / "gpui.patch").write_text(diff)
for name in ("args.json", "artifacts.jsonl"):
    shutil.copyfile(prior / name, out / name)
for name in ("after", "revised"):
    shutil.copytree(prior / name, out / name)
with tempfile.TemporaryDirectory(dir=out) as tmp:
    pristine = Path(tmp) / "gpui"
    shutil.copytree(gp, pristine)
    for base in (pristine, out / "revised"):
        initial = (base / src).read_text()
        (base / test).parent.mkdir(exist_ok=True)
        subprocess.run(["patch", "-p1", "-F0"], cwd=base, input=diff, text=True, check=True)
        assert (base / src).read_text() == change(initial)
        assert (base / test).read_text() == suite
        for name in (src, test):
            print(base.name, name, hashlib.sha256((base/name).read_bytes()).hexdigest())
print("gpui.patch", hashlib.sha256(diff.encode()).hexdigest())
