//! Window-owned Quick Look. The provider has already read the selected
//! file's metadata. QLPreviewView loads the item asynchronously.
#![allow(
    unsafe_code,
    reason = "QuickLookUI's public NSView subclass and GPUI's borrowed AppKit view"
)]
use {
    gpui_kit::Window,
    moonframe_core::Workspace,
    objc2::{
        class, msg_send,
        rc::{Allocated, Retained},
    },
    objc2_app_kit::NSView,
    objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSURL},
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
};

#[link(name = "QuickLookUI", kind = "framework")]
unsafe extern "C" {}

#[derive(Default)]
pub(crate) struct Surface {
    preview: Option<(String, Retained<NSView>)>,
}

fn selected(workspace: &Workspace) -> Option<&str> {
    let fs = workspace.host_value("fs")?;
    let item = fs.get("preview")?;
    if item.get("native")?.as_bool() != Some(true) || fs.get("desktop")?.as_bool() != Some(true) {
        return None;
    }
    let path = item.get("path")?.as_str()?;
    let slot = workspace.slot(fs.get("file_exchange")?.as_str()?)?;
    (slot.state_field("quicklook")?.as_bool()?
        && slot.state_field("selected")?.as_str()? == path
        && slot.state_field("sheet").and_then(|d| d.as_bool()) != Some(true))
    .then_some(path)
}

pub(crate) fn parent(window: &Window) -> Option<&NSView> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(native) = handle.as_raw() else {
        return None;
    };
    // SAFETY: the GPUI view remains alive for this window borrow on the main thread.
    Some(unsafe { native.ns_view.cast::<NSView>().as_ref() })
}

impl Surface {
    pub(crate) fn sync(&mut self, workspace: &Workspace, window: &Window) {
        let Some(path) = selected(workspace) else {
            self.close();
            return;
        };
        let Some(parent) = parent(window) else {
            return;
        };
        let size = parent.bounds().size;
        let scale = f64::from(crate::zoom::scale());
        let width = (700. * scale).min(size.width - 36.);
        let height = (368. * scale).min(size.height - 180.);
        if width <= 0. || height <= 0. {
            self.close();
            return;
        }
        let rect = NSRect::new(
            NSPoint::new(
                (size.width - width) * 0.5,
                (size.height - height) * 0.5 + 12. * scale,
            ),
            NSSize::new(width, height),
        );
        if self.preview.is_none() {
            // SAFETY: QLPreviewView inherits NSView and has this designated initializer.
            let view: Option<Retained<NSView>> = unsafe {
                let alloc: Allocated<NSView> = msg_send![class!(QLPreviewView), alloc];
                msg_send![alloc,initWithFrame:rect,style:0usize]
            };
            let Some(view) = view else {
                return;
            };
            parent.addSubview(&view);
            self.preview = Some((String::new(), view));
        }
        if let Some((current, view)) = &mut self.preview {
            if view.frame() != rect {
                view.setFrame(rect);
            }
            if current != path {
                let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(path), false);
                // SAFETY: NSURL implements QLPreviewItem. The view retains it.
                unsafe {
                    let _: () = msg_send![&**view,setPreviewItem:&*url];
                }
                *current = path.to_owned();
            }
        }
    }

    fn close(&mut self) {
        if let Some((_, view)) = self.preview.take() {
            // SAFETY: this is the QLPreviewView we created above.
            unsafe {
                let _: () = msg_send![&*view, close];
            }
            view.removeFromSuperview();
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        self.close();
    }
}
