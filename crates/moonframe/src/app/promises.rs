//! File promises don't supply local paths at drag start. Only the dedicated
//! attachment target accepts them. The ordinary GPUI file targets stay intact.
#![allow(
    unsafe_code,
    reason = "AppKit dragging destination and typed promise completion block"
)]
use {
    crate::{app::MoonframeApp, natives::quicklook::parent},
    futures::{
        StreamExt as _,
        channel::mpsc::{UnboundedSender, unbounded},
    },
    gpui_kit::{Context, Window},
    moonframe_core::{Action, Data},
    objc2::{
        ClassType as _, DefinedClass as _, MainThreadMarker, MainThreadOnly as _, define_class,
        msg_send,
        rc::Retained,
        runtime::{NSObjectProtocol, ProtocolObject},
    },
    objc2_app_kit::{
        NSDragOperation, NSDraggingDestination, NSDraggingInfo, NSFilePromiseReceiver, NSView,
    },
    objc2_foundation::{
        NSArray, NSDictionary, NSError, NSOperationQueue, NSPoint, NSRect, NSSize, NSString, NSURL,
    },
    std::{
        cell::RefCell,
        fs, io,
        path::{Path, PathBuf},
        ptr::NonNull,
    },
};

type DropRequest = (PathBuf, Vec<Retained<NSFilePromiseReceiver>>);
struct Target {
    folder: RefCell<PathBuf>,
    send: UnboundedSender<DropRequest>,
}

define_class!(
    // SAFETY: this NSView subclass only implements the public drag callbacks
    // and has no custom deallocation or foreign-owned instance fields.
    #[unsafe(super(NSView))]
    #[thread_kind = objc2::MainThreadOnly]
    #[name = "MoonframeAttachmentTarget"]
    #[ivars=Target]
    struct Attachments;
    unsafe impl NSObjectProtocol for Attachments {}
    unsafe impl NSDraggingDestination for Attachments {
        #[unsafe(method(draggingEntered:))]
        fn entered(&self, _: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            NSDragOperation::Copy
        }

        #[unsafe(method(draggingUpdated:))]
        fn updated(&self, _: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            NSDragOperation::Copy
        }

        #[unsafe(method(prepareForDragOperation:))]
        fn prepare(&self, _: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            true
        }

        #[unsafe(method(performDragOperation:))]
        fn perform(&self, drag: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            let classes = NSArray::from_slice(&[NSFilePromiseReceiver::class()]);
            // SAFETY: the only requested class implements NSPasteboardReading.
            let Some(items) = (unsafe {
                drag.draggingPasteboard()
                    .readObjectsForClasses_options(&classes, None)
            }) else {
                return false.into();
            };
            let promises: Vec<_> = items
                .iter()
                .filter_map(|obj| obj.downcast::<NSFilePromiseReceiver>().ok())
                .collect();
            !promises.is_empty()
                && self
                    .ivars()
                    .send
                    .unbounded_send((self.ivars().folder.borrow().clone(), promises))
                    .is_ok()
        }
    }
);

// Create an exclusive folder for each promise, so a sender's filename
// can never overwrite an existing document or another sender's file.
fn destination(parent: &Path) -> io::Result<PathBuf> {
    use std::os::unix::fs::DirBuilderExt as _;
    for n in 1..=9999 {
        let path = parent.join(if n == 1 {
            "Received Files".into()
        } else {
            format!("Received Files {n}")
        });
        match fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("Too many Received Files folders"))
}

#[derive(Default)]
pub(super) struct FileSurface {
    attachments: Option<Retained<Attachments>>,
    external: Option<String>,
    pub preview: crate::natives::quicklook::Surface,
}

impl MoonframeApp {
    // GPUI recreates hitboxes on redraw. Keep hover identity on the window
    // and disclose no external filenames to the browser until an actual drop.
    pub(crate) fn file_hover(
        &mut self,
        folder: &str,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = &mut self.file_surface.external;
        if (current.as_deref() == Some(folder)) == over
            || self
                .workspace
                .host_value("fs")
                .and_then(|fs| fs.get("file_exchange"))
                .and_then(Data::as_str)
                != Some("browser")
        {
            return;
        }
        *current = Some(if over {
            folder.to_owned()
        } else {
            String::new()
        });
        self.dispatch_via(
            "browser",
            &Action::Send {
                to: None,
                msg: Data::map([
                    ("drop_into", folder.to_owned().into()),
                    ("external", true.into()),
                    (
                        "phase",
                        if over {
                            "over".into()
                        } else {
                            "leave".into()
                        },
                    ),
                ]),
            },
            moonframe_activity::Via::Drag,
            None,
            window,
            cx,
        );
    }

    pub(super) fn finish_file_hover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.file_surface.external.is_some() && !cx.has_active_drag() {
            self.file_surface.external = None;
            cx.defer_in(window, |app, window, cx| {
                app.dispatch_via(
                    "browser",
                    &Action::Send {
                        to: None,
                        msg: Data::map([("external_end", true.into())]),
                    },
                    moonframe_activity::Via::Drag,
                    None,
                    window,
                    cx,
                );
            });
        }
    }

    pub(super) fn attachment_target(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(path) = self
            .workspace
            .host_value("fs")
            .filter(|fs| {
                fs.get("desktop").and_then(|v| v.as_bool()) == Some(true)
                    && fs.get("file_exchange").and_then(|v| v.as_str()) == Some("browser")
            })
            .and_then(|fs| fs.get("path"))
            .and_then(|v| v.as_str())
        else {
            if let Some(target) = self.file_surface.attachments.take() {
                target.removeFromSuperview();
            }
            return;
        };
        let (Some(main), Some(view)) = (MainThreadMarker::new(), parent(window)) else {
            return;
        };
        let scale = f64::from(crate::zoom::scale());
        let size = view.bounds().size;
        let rect = NSRect::new(
            NSPoint::new(
                size.width - 154. * scale,
                if view.isFlipped() {
                    size.height - 24. * scale
                } else {
                    0.
                },
            ),
            NSSize::new(154. * scale, 24. * scale),
        );
        if let Some(target) = &self.file_surface.attachments {
            if *target.ivars().folder.borrow() != Path::new(path) {
                *target.ivars().folder.borrow_mut() = path.into();
            }
            if target.frame() != rect {
                target.setFrame(rect);
            }
            return;
        }
        let (send, mut requests) = unbounded::<DropRequest>();
        let instance = Attachments::alloc(main).set_ivars(Target {
            folder: RefCell::new(path.into()),
            send,
        });
        // SAFETY: designated NSView initializer for our freshly allocated view.
        let target: Retained<Attachments> =
            unsafe { msg_send![super(instance),initWithFrame:rect] };
        target.registerForDraggedTypes(&NSFilePromiseReceiver::readableDraggedTypes());
        view.addSubview(&target);
        self.file_surface.attachments = Some(target);
        let (reply, mut replies) = unbounded::<String>();
        cx.spawn(async move |this, cx| {
            while let Some(message) = replies.next().await {
                if this
                    .update(cx, |app, cx| app.show_toast_text(message.into(), cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |_, cx| {
            let queue = NSOperationQueue::new();
            while let Some((folder, items)) = requests.next().await {
                for item in items {
                    let root = folder.clone();
                    let path = match cx
                        .background_executor()
                        .spawn(async move { destination(&root) })
                        .await
                    {
                        Ok(path) => path,
                        Err(e) => {
                            let _ =
                                reply.unbounded_send(format!("Could not receive attachment: {e}"));
                            continue;
                        },
                    };
                    let url = NSURL::fileURLWithPath_isDirectory(
                        &NSString::from_str(&path.to_string_lossy()),
                        true,
                    );
                    let notify = reply.clone();
                    let reader =
                        block2::RcBlock::new(move |_: NonNull<NSURL>, error: *mut NSError| {
                            // SAFETY: AppKit keeps the optional error live throughout the callback.
                            let message = match unsafe { error.as_ref() } {
                                Some(error) => format!("Attachment failed: {error}"),
                                None => format!("Received attachment in {}", path.display()),
                            };
                            let _ = notify.unbounded_send(message);
                        });
                    // SAFETY: empty options, asynchronous serializable callback,
                    // and a dedicated operation queue for the receiver.
                    unsafe {
                        item.receivePromisedFilesAtDestination_options_operationQueue_reader(
                            &url,
                            &NSDictionary::new(),
                            &queue,
                            &reader,
                        );
                    }
                }
            }
        })
        .detach();
    }
}
