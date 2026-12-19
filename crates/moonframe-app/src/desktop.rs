//! Explicit development pairing. Only the starter binary can become the
//! helper. Never run an executable or open a path named in a Luau request.
use {
    crate::Moonframe,
    moonframe_audio::{PreviewError, PreviewPlayer, SystemBackend},
    moonframe_core::Workspace,
    moonframe_desktop::{
        Error, MAX_BYTES, State,
        transport::{self, Outcome, Peer, Playback},
    },
    moonframe_fs::offer::{self, WavOffer},
    moonframe_providers::desktop::{DesktopHost, Selection},
    std::{
        env,
        path::PathBuf,
        process::{Command, ExitCode},
        sync::atomic::{AtomicBool, Ordering},
    },
};

pub(super) fn install(app: Moonframe) -> Moonframe {
    let Some(path) = env::var_os("MOONFRAME_DESKTOP_PLAYER").map(PathBuf::from) else {
        return app;
    };
    if !path.join("main.luau").is_file() {
        return app;
    }
    let player = Workspace::open(path, false);
    match DesktopHost::player(&player, "browser", capture, play) {
        Ok(host) => app.desktop(host),
        Err(_) => app,
    }
}

fn map_error(error: offer::Error) -> Error {
    match error {
        offer::Error::Stale => Error::Stale,
        offer::Error::Denied | offer::Error::Cancelled => Error::Denied,
        offer::Error::TooLarge => Error::TooLarge,
        offer::Error::Unsupported => Error::Unsupported,
    }
}

fn capture(ws: &Workspace, from: &str, ticket: &str) -> Result<Selection, Error> {
    let offer = WavOffer::selected(ws, from, ticket).map_err(map_error)?;
    Ok(Selection {
        revision: offer.revision(),
        read: Box::new(move |stop| {
            offer
                .snapshot(MAX_BYTES, || stop.load(Ordering::Acquire))
                .map_err(map_error)
        }),
    })
}

fn play(bytes: &[u8], op: &str, stop: &AtomicBool, started: &dyn Fn()) -> Result<State, Error> {
    let mut command = Command::new(env::current_exe().map_err(|_| Error::Unavailable)?);
    command.arg("--desktop-player-peer");
    let peer = Peer::spawn(&mut command).map_err(|_| Error::Unavailable)?;
    match peer
        .play(op, bytes, stop, started)
        .map_err(|_| Error::Unavailable)?
    {
        Outcome::Completed => Ok(State::Completed),
        Outcome::Cancelled => Ok(State::Cancelled),
        Outcome::Unknown => Ok(State::Unknown),
        Outcome::Failed(code) => Err(match code.as_str() {
            "invalid" => Error::Invalid,
            "too_large" => Error::TooLarge,
            _ => Error::DeviceFailed,
        }),
    }
}

struct Playing(PreviewPlayer);

impl Playback for Playing {
    fn finished(&mut self) -> Result<bool, String> {
        self.0.finished().map_err(|_| "device_failed".into())
    }
}

pub(super) fn serve() -> ExitCode {
    let result = transport::serve(|bytes| {
        PreviewPlayer::start(&SystemBackend, bytes)
            .map(Playing)
            .map_err(|e| {
                match e {
                    PreviewError::Device => "device_failed",
                    PreviewError::TooLarge => "too_large",
                    PreviewError::Invalid => "invalid",
                }
                .to_owned()
            })
    });
    if result.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests;
