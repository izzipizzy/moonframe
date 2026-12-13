// SPDX-License-Identifier: GPL-3.0-or-later
#![recursion_limit = "256"]
// keep-sorted start
mod account;
mod audio;
mod catalog;
mod commands;
mod direct;
mod heos;
mod library;
mod wire;
// keep-sorted end

use crate::audio::Audio;
use crate::catalog::{Page, Song, shelves};
use crate::library::Library;
use anyhow::{Context as _, Result, ensure};
use futures::StreamExt as _;
use music::{ProviderSession, SignIn};
use serde_json::{Value as V, json};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

type Sender = mpsc::UnboundedSender<Event>;
fn text<'a>(value: &'a V, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}
enum Event {
    Input(V),
    Quit,
    Scan(Vec<Song>),
    SavedError,
    Session(u64, Result<Option<Box<ProviderSession>>>),
    Songs(u64, Result<Vec<Song>>),
    Covers(u64, Vec<(String, String)>),
    Favorite(u64, String, bool, bool),
    Timeout(u64),
    Started(u64, Box<dyn music::Player>, Duration),
    Playback(u64, Box<music::PlaybackEvent>),
    Failure(u64, &'static str),
    Lyrics(u64, V),
    Connect(u64, Box<music::connect::Event>),
    Found(Result<Vec<V>>),
    Heos(u64, heos::Update),
    Outputs(Vec<V>),
}
struct State {
    local: Library,
    remote: Library,
    page: Page,
    collection: Option<V>,
    secret: String,
    cache: PathBuf,
    local_provider: account::Provider,
    provider: Option<account::Provider>,
    session: Option<Box<ProviderSession>>,
    tx: Sender,
    http: reqwest::Client,
    epoch: u64,
    revision: u64,
    login: Option<JoinHandle<()>>,
    search: Option<JoinHandle<()>>,
    covers: Option<JoinHandle<()>>,
    audio: Audio,
    heos: heos::Receiver,
    receiver_events: mpsc::Sender<Event>,
    outputs: Vec<V>,
    output: Option<String>,
    pending: usize,
    error: String,
    save: tokio::sync::watch::Sender<Option<Vec<u8>>>,
}
impl State {
    fn streaming(&self) -> bool {
        !self.page.service.is_empty()
    }
    fn lib(&self) -> &Library {
        if self.streaming() {
            &self.remote
        } else {
            &self.local
        }
    }
    fn active(&mut self) -> &mut Library {
        if self.streaming() {
            &mut self.remote
        } else {
            &mut self.local
        }
    }
    fn gain(&self) -> f32 {
        if self.audio.muted {
            0.
        } else {
            self.local.saved.volume.clamp(0., 100.) as f32 / 100.
        }
    }
    fn save(&self) {
        if let Ok(bytes) = serde_json::to_vec(&self.local.saved) {
            self.save.send_replace(Some(bytes));
        }
    }
    fn view(&self) -> V {
        let lib = self.lib();
        let mut v = lib.view();
        let audio = &self.audio;
        let status = if self.heos.waiting() {
            "loading"
        } else {
            audio.status
        };
        let elapsed = if self.heos.waiting() {
            0.
        } else {
            audio.elapsed
        };
        let service = &self.page.service;
        let tabs = shelves(service);
        let signed = self.session.as_ref().is_some_and(|s| s.authenticated);
        let mut heos = self.heos.info.clone();
        heos["players"] = json!(self.heos.choices);
        let devices = audio.devices();
        let device_name = if self.heos.selected() {
            text(&heos["player"], "name")
        } else {
            devices
                .iter()
                .find(|d| d["id"] == audio.device)
                .map_or("This Mac", |d| text(d, "name"))
        };
        let current = self
            .output
            .as_ref()
            .and_then(|id| self.outputs.iter().find(|d| d["id"] == *id))
            .or_else(|| self.outputs.iter().find(|d| d["system"] == true));
        let fields = json!({
            "error": self.error, "lines": audio.lines, "pending": self.pending,
            "playing": status == "playing", "buffering": status == "loading", "playback": status,
            "elapsed": elapsed, "position": elapsed, "volume": self.local.saved.volume,
            "muted": audio.muted, "heos": heos,
            "outputs": {"devices": self.outputs, "current": current, "error": ""},
            "remote": self.streaming(), "catalogue": !tabs.is_empty(),
            "service": self.streaming().then_some(service), "services": catalog::SERVICES,
            "shelves": tabs, "section": self.page.section, "collection": self.collection,
            "start": lib.offset, "page_size": library::PAGE, "total": lib.keys.len(),
            "revision": self.revision, "searched": !self.page.query.is_empty(),
            "busy": self.search.is_some() || self.login.is_some(),
            "connected": self.session.is_some() || service == "Audius",
            "authorized": signed, "authorizing": self.login.is_some(),
            "device": audio.device, "deviceName": device_name, "devices": devices,
            "canPrev": lib.saved.index > 0, "canNext": lib.saved.index + 1 < lib.saved.order.len(),
        });
        if let (Some(out), V::Object(extra)) = (v.as_object_mut(), fields) {
            out.extend(extra);
        }
        v
    }
    fn auth(&mut self, method: Option<SignIn>) {
        let Some(provider) = self.provider.clone() else {
            return;
        };
        if self.login.is_some() {
            return;
        }
        let epoch = self.epoch;
        let tx = self.tx.clone();
        self.login = Some(tokio::spawn(async move {
            let result =
                tokio::time::timeout(Duration::from_secs(180), account::session(provider, method))
                    .await
                    .map_err(anyhow::Error::from)
                    .and_then(|r| r);
            let _ = tx.send(Event::Session(
                epoch,
                result.map(|session| session.map(Box::new)),
            ));
        }));
    }
    fn browse(&mut self) {
        self.revision += 1;
        if let Some(search) = self.search.take() {
            search.abort();
        }
        if let Some(covers) = self.covers.take() {
            covers.abort();
        }
        if !self.streaming()
            || self.page.service == "Direct URL"
            || (matches!(self.page.service.as_str(), "Subsonic" | "Jellyfin")
                && self.session.is_none())
        {
            return;
        }
        let api = self.session.as_ref().map(|s| s.api.clone());
        let http = self.http.clone();
        let page = self.page.clone();
        let tx = self.tx.clone();
        let generation = self.revision;
        self.search = Some(tokio::spawn(async move {
            let result = tokio::time::timeout(Duration::from_secs(45), page.load(&http, api))
                .await
                .map_err(anyhow::Error::from)
                .and_then(|x| x);
            let _ = tx.send(Event::Songs(generation, result));
        }));
    }
    fn art(&mut self) {
        if let Some(old) = self.covers.take() {
            old.abort();
        }
        let http = self.http.clone();
        let cache = self.cache.clone();
        let tx = self.tx.clone();
        let rev = self.revision;
        let jobs: Vec<_> = self
            .remote
            .keys
            .iter()
            .skip(self.remote.offset)
            .take(library::PAGE)
            .filter_map(|id| {
                let song = self.remote.songs.get(id)?;
                if song.meta["cover"].is_string() {
                    return None;
                }
                Some((id.clone(), song.art.clone()?))
            })
            .collect();
        self.covers = Some(tokio::spawn(async move {
            let mut results = futures::stream::iter(jobs)
                .map(|(id, url)| {
                    let http = &http;
                    let cache = &cache;
                    async move {
                        catalog::artwork(http, &url, cache)
                            .await
                            .ok()
                            .map(|path| (id, path))
                    }
                })
                .buffer_unordered(6)
                .chunks(6);
            while let Some(batch) = results.next().await {
                let covers: Vec<_> = batch.into_iter().flatten().collect();
                if !covers.is_empty() {
                    let _ = tx.send(Event::Covers(rev, covers));
                }
            }
        }));
    }
    fn handle(&mut self, event: Event) -> Result<bool> {
        match event {
            Event::Input(msg) => {
                self.error.clear();
                self.command(&msg)?;
            }
            Event::SavedError => anyhow::bail!("Could not save the local library."),
            Event::Scan(items) => {
                self.pending = self.pending.saturating_sub(1);
                ensure!(!items.is_empty(), "No supported audio files found.");
                self.local.import(items);
                self.save();
            }
            Event::Session(epoch, result) if epoch == self.epoch => {
                self.login = None;
                match result {
                    Ok(session) => {
                        self.session = session;
                        if self.page.service == "Spotify"
                            && let Some(connect) =
                                self.session.as_ref().and_then(|s| s.api.connect())
                        {
                            self.audio.attach(connect, self.tx.clone(), self.epoch);
                        }
                    }
                    Err(_) => {
                        self.error = format!(
                            "Could not connect to {}. Check your account and connection.",
                            self.page.service
                        )
                    }
                }
                self.browse();
            }
            Event::Songs(rev, rows) if rev == self.revision => {
                self.search = None;
                let rows = rows.map_err(|_| {
                    anyhow::anyhow!(
                        "Could not load {}. Check your network or sign in again.",
                        self.page.service
                    )
                })?;
                self.remote.groups = self.page.grouped();
                self.remote.keys.clear();
                self.remote
                    .songs
                    .retain(|id, _| self.remote.saved.order.contains(id));
                let mut seen = std::collections::HashSet::new();
                for mut row in rows {
                    let key = row.key().to_string();
                    if seen.insert(key.clone()) {
                        if let Some(existing) = self.remote.songs.get(&key) {
                            row.meta["cover"] = existing.meta["cover"].clone();
                        }
                        if let Some(liked) = row.meta["favorite"].as_bool() {
                            self.remote.saved.likes.retain(|k| k != &key);
                            if liked {
                                self.remote.saved.likes.push(key.clone());
                            }
                        }
                        self.remote.keys.push(key.clone());
                        self.remote.songs.insert(key, row);
                    }
                }
                self.art();
            }
            Event::Covers(rev, items) if rev == self.revision => {
                for (id, path) in items {
                    if let Some(song) = self.remote.songs.get_mut(&id) {
                        song.meta["cover"] = json!(path);
                    }
                }
            }
            Event::Favorite(epoch, id, liked, ok) if epoch == self.epoch => {
                ensure!(ok, "Could not update Jellyfin favorites.");
                self.remote.saved.likes.retain(|k| k != &id);
                if liked {
                    self.remote.saved.likes.push(id);
                } else if self.page.section == "Favorites" {
                    self.browse();
                }
            }
            Event::Started(serial, p, at) if serial == self.audio.serial => {
                let requested = Duration::from_secs_f64(self.audio.elapsed);
                if requested != at {
                    p.seek(requested);
                }
                self.audio.player = Some(p);
                return Ok(false);
            }
            Event::Timeout(serial)
                if serial == self.audio.serial && self.audio.status == "loading" =>
            {
                self.stop();
                anyhow::bail!("Playback timed out. Choose a track to retry.")
            }
            Event::Failure(serial, message) if serial == self.audio.serial => {
                self.stop();
                anyhow::bail!(message)
            }
            Event::Playback(serial, event) if serial == self.audio.serial => {
                if let music::PlaybackEvent::Titled {
                    title: Some(title), ..
                } = &*event
                    && let Some(id) = self.remote.current().map(|s| s.key().to_owned())
                    && let Some(song) = self.remote.songs.get_mut(&id)
                {
                    song.meta["artist"] = json!(title);
                }
                if let music::PlaybackEvent::Length { duration, .. } = &*event
                    && self.page.service == "Direct URL"
                    && let Some(id) = self.remote.current().map(|song| song.key().to_owned())
                    && let Some(song) = self.remote.songs.get_mut(&id)
                {
                    song.meta["duration"] = json!(duration.as_secs());
                }
                match self.audio.event(*event) {
                    Ok(true) => {
                        self.stop();
                        if self.active().advance(1, true) {
                            self.play()?;
                        } else if !shelves(&self.page.service).is_empty() {
                            self.remote.saved.order.clear();
                        }
                    }
                    Err(error) => {
                        self.stop();
                        return Err(error);
                    }
                    _ => {}
                }
            }
            Event::Lyrics(serial, v) if serial == self.audio.serial => self.audio.lines = v,
            Event::Connect(epoch, change) if epoch == self.epoch => {
                if let Some(cmd) = self.audio.change(*change, &mut self.remote) {
                    self.command(&cmd)?;
                }
            }
            Event::Found(players) => {
                self.heos.info["searching"] = json!(false);
                self.heos.choices = players?;
            }
            Event::Heos(epoch, update) if epoch == self.heos.generation => match update {
                heos::Update::Status(v) => self.heos.update(&v),
                heos::Update::Failed => {
                    self.stop();
                    self.heos.disconnect();
                    anyhow::bail!("HEOS connection lost. Check receiver and network access.")
                }
                heos::Update::Started(serial) if serial == self.audio.serial => {
                    self.heos.info["streaming"] = json!(true);
                }
                heos::Update::Stopped(serial) if serial == self.audio.serial => {
                    self.stop();
                    anyhow::bail!("HEOS stopped playing this stream.")
                }
                _ => return Ok(false),
            },
            Event::Outputs(devices) => {
                if devices == self.outputs {
                    return Ok(false);
                }
                self.outputs = devices;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

async fn outputs(tx: Sender) {
    let mut changes = sound::output::watch_device_changes();
    loop {
        let devices = devices().await;
        if tx.send(Event::Outputs(devices)).is_err() || changes.changed().await.is_err() {
            break;
        }
    }
}

async fn run(root: PathBuf, cache: PathBuf) -> Result<()> {
    let local = Library::open(&root, &cache)?;
    let (tx, mut rx) = mpsc::unbounded_channel();
    // Apply backpressure even if a receiver floods us with short, valid events.
    let (receiver_events, mut replies) = mpsc::channel(16);
    let (save, mut pending) = tokio::sync::watch::channel::<Option<Vec<u8>>>(None);
    let input = tx.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Ok(mut data) = serde_json::from_str::<V>(&line)
                && data["message"].is_object()
                && input.send(Event::Input(data["message"].take())).is_err()
            {
                break;
            }
        }
        let _ = input.send(Event::Quit);
    });
    let events = tx.clone();
    let writer = tokio::spawn(async move {
        while pending.changed().await.is_ok() {
            let Some(bytes) = pending.borrow_and_update().clone() else {
                continue;
            };
            let temp = root.join(format!("library-{}.tmp", std::process::id()));
            if tokio::fs::write(&temp, bytes).await.is_err()
                || tokio::fs::rename(&temp, root.join("library.json"))
                    .await
                    .is_err()
            {
                let _ = events.send(Event::SavedError);
            }
        }
    });
    let local_provider = Arc::new(local::LocalProvider::new(
        cache.clone(),
        storage::Database::standard(),
        storage::Cache::standard(),
    ));
    let mut state = State {
        local,
        remote: Library::streaming(),
        page: Page::default(),
        collection: None,
        secret: String::new(),
        cache,
        local_provider,
        provider: None,
        session: None,
        tx: tx.clone(),
        http: reqwest::Client::builder()
            .timeout(Duration::from_secs(18))
            .build()?,
        epoch: 0,
        revision: 0,
        login: None,
        search: None,
        covers: None,
        audio: Audio::default(),
        heos: heos::Receiver::default(),
        receiver_events,
        outputs: vec![],
        output: None,
        pending: 0,
        error: String::new(),
        save,
    };
    tokio::spawn(outputs(tx));
    state.lyrics();
    let mut snapshot = state.view();
    let mut dirty = true;
    loop {
        if dirty && writeln!(std::io::stdout().lock(), "{snapshot}").is_err() {
            break;
        }
        dirty = false;
        let event = tokio::select! {
            Some(event) = rx.recv() => event,
            Some(event) = replies.recv() => event,
            else => break,
        };
        if matches!(event, Event::Quit) {
            break;
        }
        if let Event::Input(msg) = &event
            && let Some(secret) = msg["secret"].as_str()
        {
            state.secret = secret.into();
            continue;
        }
        let position = matches!(&event,Event::Playback(_,e) if matches!(**e,music::PlaybackEvent::Position{..}));
        match state.handle(event) {
            Ok(false) => continue,
            Ok(true) => {}
            Err(error) => state.error = error.to_string(),
        }
        if position {
            if state.heos.waiting() {
                continue;
            }
            snapshot["position"] = json!(state.audio.elapsed);
            snapshot["elapsed"] = json!(state.audio.elapsed);
        } else {
            snapshot = state.view();
        }
        dirty = true;
    }
    state.stop();
    state.heos.disconnect();
    drop(state);
    let _ = writer.await;
    Ok(())
}

// Keep existing Moonframe libraries and account grants in place. Both
// locations are private to Moonframe, separate from the upstream app.
fn library_root(base: PathBuf) -> PathBuf {
    let current = base.join("moonframe/moonwave");
    let previous = base.join("moonframe/sonora");
    if !current.exists() && previous.is_dir() {
        previous
    } else {
        current
    }
}

fn main() -> Result<()> {
    use std::os::unix::process::CommandExt as _;
    // SAFETY: no threads or runtime have started yet.
    unsafe {
        libc::umask(0o077);
    }
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 1 {
        let home = dirs::home_dir().context("Missing home folder")?;
        let dir = |name, default: &str| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map_or_else(|| home.join(default), PathBuf::from)
        };
        let root = library_root(dir("XDG_STATE_HOME", ".local/state"));
        let cache = dir("XDG_CACHE_HOME", ".cache").join("moonframe/images/moonwave");
        let data = root.join("spotify");
        std::fs::create_dir_all(&data)?;
        std::fs::create_dir_all(&cache)?;
        return Err(std::process::Command::new(std::env::current_exe()?)
            .arg("--run")
            .arg(root)
            .arg(cache)
            .env("HOME", &data)
            .env("XDG_DATA_HOME", data.join("data"))
            .env("XDG_CACHE_HOME", data.join("cache"))
            .env("XDG_CONFIG_HOME", data.join("config"))
            .env_remove("SONORA_REDIRECT_URI")
            .exec()
            .into());
    }
    let home = dirs::home_dir().context("Missing provider home")?;
    ensure!(
        (home.ends_with("moonframe/moonwave/spotify")
            || home.ends_with("moonframe/sonora/spotify"))
            && [dirs::data_local_dir(), dirs::cache_dir()]
                .iter()
                .all(|p| p.as_ref().is_some_and(|d| d.starts_with(&home))),
        "Invalid provider home"
    );
    rustls::crypto::ring::default_provider()
        .install_default()
        .ok();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    match args.as_slice() {
        [_, mode, root, cache] if mode == "--run" => {
            runtime.block_on(run(root.into(), cache.into()))
        }
        #[cfg(target_os = "macos")]
        [_, mode, name] if mode == "--sign-in" => runtime
            .block_on(account::authorize(name))
            .map_err(|_| anyhow::anyhow!("Authorization was not completed.")),
        _ => anyhow::bail!("Unknown mode"),
    }
}

async fn devices() -> Vec<V> {
    tokio::task::spawn_blocking(|| {
        sound::output::devices()
            .into_iter()
            .filter(|d| !d.direct)
            .map(|d| {
                let airplay = format!("{} {} {:?}", d.name, d.id, d.detail)
                    .to_lowercase()
                    .contains("airplay");
                json!({"id":d.id,"name":d.name,"system":d.system,"airplay":airplay})
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use crate::library_root;
    #[test]
    fn moonwave_reuses_only_the_legacy_moonframe_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();
        let root = || library_root(base.to_owned());
        let current = base.join("moonframe/moonwave");
        let previous = base.join("moonframe/sonora");
        std::fs::create_dir_all(base.join("sonora")).unwrap();
        assert_eq!(root(), current);
        std::fs::create_dir_all(&previous).unwrap();
        assert_eq!(root(), previous);
        std::fs::create_dir_all(&current).unwrap();
        assert_eq!(root(), current);
    }
}
