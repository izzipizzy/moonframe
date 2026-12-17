"""Apply the prior standalone diff in scratch and replace global pointer injection."""
import difflib
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys

here = Path(__file__).resolve().parent
old = here.parent / "custom-press"
cache, base = map(lambda s: Path(s).resolve(), sys.argv[1:3])
gp, = (Path.home()/".cargo").glob("registry/src/index.crates.io-*/gpui-0.3.0")
root = base / "revised"
publish = sys.argv[3:] == ["patch"]
if not publish:
    for name in ("args.json","artifacts.jsonl"):
        shutil.copyfile(cache / name, base / name)
    shutil.copytree(gp,root,dirs_exist_ok=True)
    with (old/"gpui.patch").open() as diff:
        subprocess.run(["patch","-F0","-p1"],cwd=root,stdin=diff,check=True)

def change(name, before, after):
    p = root / name
    text = p.read_text()
    assert text.count(before)==1, (name,before)
    p.write_text(text.replace(before,after))

press = "src/window/a11y/press.rs"
window = "src/window.rs"
div = "src/elements/div.rs"
if not publish:
    change(press,"    Element(Point<Pixels>),", """    Element(Point<Pixels>),
    #[cfg(not(target_family = "wasm"))]
    Bound {
        center: Point<Pixels>,
        hitbox: crate::HitboxId,
        listeners: smallvec::SmallVec<[crate::ClickListener; 1]>,
    },""")
    change(press,"    fn insert(&mut self,", """    // Bind only this element's own click callbacks. Hit testing a point alone
    // cannot identify a target when siblings or ancestors overlap.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn bind(
        &mut self,
        id: NodeId,
        hitbox: crate::HitboxId,
        listeners: &[crate::ClickListener],
    ) {
        if let Some(target) = self.by_id.get_mut(&id)
            && let ClickTarget::Element(center) = target
        {
            *target = ClickTarget::Bound {
                center: *center,
                hitbox,
                listeners: listeners.iter().cloned().collect(),
            };
        }
    }

    fn insert(&mut self,""")
    change(div,"                                            self.paint_mouse_listeners(", """                                            #[cfg(not(target_family = "wasm"))]
                                            if window.a11y.is_active()
                                                && !self.click_listeners.is_empty()
                                                && let Some(id) = global_id
                                            {
                                                window.a11y.click_targets.bind(
                                                    id.accesskit_node_id(),
                                                    hitbox.id,
                                                    &self.click_listeners,
                                                );
                                            }
                                            self.paint_mouse_listeners(""")
    text = (root / window).read_text()
    i = text.index("                if let Some(&a11y::press::ClickTarget::Element(center))")
    j = text.index("            accesskit::Action::Focus =>",i)
    change(window,text[i:j],"""                let Some(a11y::press::ClickTarget::Bound {
                    center,
                    hitbox,
                    listeners,
                }) = self.a11y.click_targets.get(&request.target_node)
                else {
                    return;
                };
                let center = *center;
                let hits = self.rendered_frame.hit_test(center);
                if !hits.ids[..hits.hover_hitbox_count].contains(hitbox) {
                    return;
                }

                // Keep the historical click payload without broadcasting down/up
                // events to unrelated controls or disturbing pointer capture.
                let event = crate::ClickEvent::Mouse(crate::MouseClickEvent {
                    down: crate::MouseDownEvent {
                        button: MouseButton::Left,
                        position: center,
                        modifiers: Modifiers::default(),
                        click_count: 1,
                        first_mouse: false,
                    },
                    up: MouseUpEvent {
                        button: MouseButton::Left,
                        position: center,
                        modifiers: Modifiers::default(),
                        click_count: 1,
                    },
                });
                for listener in listeners.clone() {
                    listener(&event, self, cx);
                }
            }
""")
    shutil.copyfile(cache/"revised/src/window/a11y/debug.rs", root/"src/window/a11y/debug.rs")

files = ["src/element.rs", div, window, "src/window/a11y.rs", press]
diff = []
if publish:
    debug = "src/window/a11y/debug.rs"
    files.extend([debug,"src/window/a11y/debug/listener_press.rs","src/window/a11y/debug/overlap.rs","src/window/a11y/debug/pointer.rs"])
for name in files:
    orig = (gp/name).read_text() if (gp/name).exists() else ""
    if name.endswith("/overlap.rs"):
        code = (here/"overlap.rs").read_text()
    elif name.endswith("/pointer.rs"):
        code = (here/"pointer.rs").read_text()
    elif name.endswith("/debug.rs"):
        code = orig + """
#[cfg(all(test, not(target_family = "wasm")))]
mod listener_press;
#[cfg(all(test, not(target_family = "wasm")))]
mod overlap;
#[cfg(all(test, not(target_family = "wasm")))]
mod pointer;
"""
    else:
        code = (root/name).read_text()
    print(name,hashlib.sha256(code.encode()).hexdigest())
    diff.extend(difflib.unified_diff(orig.splitlines(True),code.splitlines(True),
                                     "a/"+name if orig else "/dev/null", "b/"+name))
if publish:
    (base/"gpui.patch").write_text("".join(diff))

