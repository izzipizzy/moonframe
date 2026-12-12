//! Blocking calendar adapters. Call from a connection-owning worker.
// keep-sorted start
mod dav;
mod duration;
mod event;
mod folder;
mod google;
mod http;
mod ical;
mod imip;
// keep-sorted end

pub use {
    dav::CalDav,
    event::{Calendar, CalendarApi, Event, Invitation, Window},
    folder::{Folder, FolderFingerprint},
    google::Google,
    http::Error,
    imip::{MailReply, mail_reply},
};
