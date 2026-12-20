// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{Event, Sender, catalog::Song, library::Library, text};
use anyhow::{Context as _, Result, ensure};
use music::connect::{
    Command, Connect, Event as Change, Mode, QueuedTrack, Request, Roster, Snapshot, Start,
};
use music::{
    Lyrics, LyricsProvider, LyricsQuery, PlaybackConfig, PlaybackEvent, PlaybackFactory, Player,
    TrackId, TrackKey,
};
use serde_json::{Value as V, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

pub fn wave(size: u32) -> Vec<u8> {
    let mut out = b"RIFF".to_vec();
    out.extend((size + 36).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    out.extend(44100u32.to_le_bytes());
    out.extend(176400u32.to_le_bytes());
    out.extend(b"\x04\0\x10\0data");
    out.extend(size.to_le_bytes());
    out
}
fn demo(path: &Path, index: u64) -> Result<()> {
    if path.exists() {
        return Ok(());
    }
    let mut out = wave(44100 * 4 * 48);
    let base = 110. * 2_f64.powf((index % 12) as f64 / 12.);
    for i in 0..44100 * 48 {
        let t = i as f64 / 44100.;
        let beat = t % 2.;
        let phase = t * base * std::f64::consts::TAU;
        let env = (beat * 10.).min(1.) * (2. - beat) * 0.5;
        let sample = (env
            * 2200.
            * (phase.sin()
                + (phase * 1.5).sin()
                + (phase * (2. + (t / 2.).floor() % 4. * 0.25)).sin())) as i16;
        out.extend(sample.to_le_bytes());
        out.extend(sample.to_le_bytes());
    }
    let tmp = path.with_extension(format!("{}.tmp", fastrand::u64(..)));
    std::fs::write(&tmp, out)?;
    std::fs::rename(tmp, path)?;
    Ok(())
}

pub async fn lyrics(song: Song, service: String) -> V {
    let meta = &song.meta;
    let lines = if let TrackId::Local(path) = song.source {
        let file = if meta["demo"] == 0 {
            "under-current.lrc".into()
        } else {
            path.with_extension("lrc")
        };
        let Ok(body) = tokio::fs::read_to_string(file).await else {
            return json!([]);
        };
        let body = body.trim_start_matches('\u{feff}');
        let parsed = lyrics::lrc::parse(body);
        if parsed.is_empty() {
            return json!(
                body.lines()
                    .take(500)
                    .map(|line| json!({"text":line}))
                    .collect::<Vec<_>>()
            );
        }
        parsed
    } else if service == "Jellyfin" {
        let query = LyricsQuery {
            title: text(meta, "title").into(),
            artist: text(meta, "artist").into(),
            album: Some(text(meta, "album").into()),
            duration: Duration::from_secs(meta["duration"].as_u64().unwrap_or_default()),
            track: Some(TrackKey {
                kind: "jellyfin",
                provider: "jellyfin",
                id: text(meta, "server_id").into(),
            }),
        };
        match jellyfin::JellyfinLyrics::new()
            .search(&query)
            .await
            .ok()
            .and_then(|v| v.into_iter().next())
            .map(|hit| hit.lyrics)
        {
            Some(Lyrics::Synced { lines }) => lines.to_vec(),
            Some(Lyrics::Plain { text, .. }) => {
                return json!(
                    text.lines()
                        .take(500)
                        .map(|line| json!({"text":line}))
                        .collect::<Vec<_>>()
                );
            }
            None => return json!([]),
        }
    } else {
        return json!([]);
    };
    json!(
        lines
            .iter()
            .take(500)
            .map(|line| json!({"text":line.text,"start_ms":line.start.as_millis()}))
            .collect::<Vec<_>>()
    )
}

pub struct Audio {
    pub serial: u64,
    pub player: Option<Box<dyn Player>>,
    task: Option<JoinHandle<()>>,
    pub status: &'static str,
    pub elapsed: f64,
    pub lines: V,
    pub muted: bool,
    pub connect: Option<Arc<Connect>>,
    pub roster: Roster,
    pub device: String,
    pub snapshot: Snapshot,
}
impl Default for Audio {
    fn default() -> Self {
        Self {
            serial: 0,
            player: None,
            task: None,
            status: "",
            elapsed: 0.,
            lines: json!([]),
            muted: false,
            connect: None,
            roster: Roster::default(),
            device: "local".into(),
            snapshot: Snapshot::default(),
        }
    }
}
impl Audio {
    pub fn attach(&mut self, connect: Arc<Connect>, tx: Sender, generation: u64) {
        if let Some(mut events) = connect.events() {
            tokio::spawn(async move {
                while let Some(event) = events.recv().await {
                    if tx
                        .send(Event::Connect(generation, Box::new(event)))
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }
        connect.send(Request::Mode(Mode::Observe));
        self.connect = Some(connect);
    }
    pub fn devices(&self) -> Vec<V> {
        let mut rows = vec![json!({"id":"local","name":"This Mac"})];
        for d in &self.roster.devices {
            rows.push(json!({"id":d.id,"name":d.name,"active":self.roster.elsewhere.as_ref().is_some_and(|r|r.device.id==d.id)}));
        }
        rows
    }
    pub fn remote(&self) -> bool {
        self.device != "local"
    }
    fn owns_remote(&self) -> bool {
        self.roster.elsewhere.as_ref().is_some_and(|r| {
            r.device.id == self.device
                && r.state.track.as_ref().map(|t| &t.id)
                    == self.snapshot.track.as_ref().map(|t| &t.id)
        })
    }
    pub fn stop(&mut self) {
        self.serial += 1;
        if let Some(task) = self.task.take() {
            task.abort();
        }
        if let Some(player) = self.player.take() {
            player.stop();
        }
        if let Some(link) = &self.connect {
            if self.remote() {
                if self.owns_remote() && self.status == "playing" {
                    link.send(Request::Control(self.device.clone(), Command::Pause));
                }
            } else if self.snapshot.track.is_some() {
                link.send(Request::Publish(None));
                link.send(Request::Mode(Mode::Observe));
            }
        }
        self.status = "";
        self.lines = json!([]);
        self.elapsed = 0.;
        self.snapshot = Snapshot::default();
    }
    pub fn toggle(&mut self) -> Result<()> {
        if self.remote() {
            ensure!(
                self.owns_remote(),
                "Spotify changed output or track. Select a song again."
            );
            if let Some(link) = &self.connect {
                link.send(Request::Control(
                    self.device.clone(),
                    if self.status == "playing" {
                        Command::Pause
                    } else {
                        Command::Play
                    },
                ));
            }
        } else if let Some(p) = &self.player {
            if self.status == "playing" {
                p.pause()
            } else {
                p.play()
            }
        }
        Ok(())
    }
    pub fn prepare(&mut self, lib: &Library, gain: f32) -> Result<()> {
        let mut queue = lib
            .saved
            .order
            .iter()
            .skip(lib.saved.index)
            .take(100)
            .filter_map(|k| lib.songs.get(k)?.source.provider())
            .map(|id| QueuedTrack::new(id.to_owned(), false));
        self.snapshot = Snapshot {
            track: queue.next(),
            upcoming: queue.collect(),
            playing: true,
            volume: gain,
            ..Default::default()
        };
        if self.remote() {
            let link = self
                .connect
                .as_ref()
                .context("Spotify Connect unavailable")?;
            ensure!(
                self.roster.devices.iter().any(|d| d.id == self.device),
                "Refresh Spotify devices."
            );
            link.send(Request::Control(
                self.device.clone(),
                Command::Start(Start {
                    state: Arc::new(self.snapshot.clone()),
                    preserve_queue: true,
                    restart: true,
                }),
            ));
        } else if let Some(link) = &self.connect {
            link.send(Request::Mode(Mode::Publish));
        }
        self.status = "loading";
        Ok(())
    }
    pub fn start(
        &mut self,
        mut song: Song,
        factory: Arc<dyn PlaybackFactory>,
        gain: f32,
        relay: Option<mpsc::Sender<Vec<u8>>>,
        tx: Sender,
    ) {
        let serial = self.serial;
        let at = Duration::from_secs_f64(self.elapsed);
        self.task = Some(tokio::spawn(async move {
            if let Some(index) = song.meta["demo"].as_u64()
                && let TrackId::Local(path) = song.source.clone()
                && !matches!(
                    tokio::task::spawn_blocking(move || demo(&path, index)).await,
                    Ok(Ok(()))
                )
            {
                let _ = tx.send(Event::Failure(serial, "Could not prepare the demo track."));
                return;
            }
            let _input = if song.meta["direct"] == true {
                match crate::direct::Input::open(&mut song.source).await {
                    Ok(input) => Some(input),
                    Err(_) => {
                        let _ =
                            tx.send(Event::Failure(serial, "Could not open the direct stream."));
                        return;
                    }
                }
            } else {
                None
            };
            let (player, mut events) = factory.start(PlaybackConfig {
                relay,
                tuning: Default::default(),
                position_interval: Duration::from_millis(500),
                gain,
                equalizer: music::equalizer::EqualizerWriter::new(
                    false,
                    music::equalizer::Curve::bands(&[]),
                )
                .reader(),
                meter: Default::default(),
                analyzer: Default::default(),
                vault: None,
            });
            if player.load(&song.source, at, false).is_err() {
                let _ = tx.send(Event::Failure(serial, "Could not open this track."));
                return;
            }
            if tx.send(Event::Started(serial, player, at)).is_err() {
                return;
            }
            while let Some(event) = events.next().await {
                if tx.send(Event::Playback(serial, Box::new(event))).is_err() {
                    return;
                }
            }
        }));
    }
    pub fn publish(&mut self) {
        if let Some(connect) = &self.connect
            && self.snapshot.track.is_some()
        {
            self.snapshot.position = Duration::from_secs_f64(self.elapsed);
            self.snapshot.playing = self.status == "playing";
            connect.send(Request::Publish(Some(Arc::new(self.snapshot.clone()))));
        }
    }
    pub fn change(&mut self, event: Change, lib: &mut Library) -> Option<V> {
        match event {
            Change::Roster(roster) => {
                self.roster = roster;
                if self.remote()
                    && !self.status.is_empty()
                    && let Some(remote) = &self.roster.elsewhere
                    && remote.device.id == self.device
                    && let Some(track) = &remote.state.track
                {
                    let id = format!("server:{}", track.id);
                    if let Some(index) = lib.saved.order.iter().position(|k| k == &id)
                        && (self.status != "loading" || lib.saved.index == index)
                    {
                        lib.saved.index = index;
                        self.snapshot.track = Some(track.clone());
                        self.status = if remote.state.playing {
                            "playing"
                        } else {
                            "paused"
                        };
                        self.elapsed = remote.state.live_position().as_secs_f64();
                    }
                }
            }
            Change::Command(cmd) if !self.remote() && self.player.is_some() => match cmd {
                Command::Play if self.status == "paused" => return Some(json!({"toggle":true})),
                Command::Pause if self.status == "playing" => return Some(json!({"toggle":true})),
                Command::Next => return Some(json!({"next":true})),
                Command::Previous => return Some(json!({"prev":true})),
                Command::Seek(at) => return Some(json!({"seek":at.as_secs_f64()})),
                Command::Volume(volume) => return Some(json!({"volume":volume*100.})),
                Command::Released => return Some(json!({"results":true})),
                _ => {}
            },
            _ => {}
        }
        None
    }
    pub fn event(&mut self, event: PlaybackEvent) -> Result<bool> {
        match event {
            PlaybackEvent::Playing { at, .. } | PlaybackEvent::Paused { at, .. } => {
                self.status = if matches!(event, PlaybackEvent::Playing { .. }) {
                    "playing"
                } else {
                    "paused"
                };
                self.elapsed = at.as_secs_f64();
                self.publish();
            }
            PlaybackEvent::Position { at, .. } => self.elapsed = at.as_secs_f64(),
            PlaybackEvent::Seeked { at, .. } => {
                self.elapsed = at.as_secs_f64();
                self.publish();
            }
            PlaybackEvent::Length { duration, .. } => self.snapshot.duration = duration,
            PlaybackEvent::Ended { .. } => return Ok(true),
            PlaybackEvent::Unsubscribed { .. } => {
                anyhow::bail!("An active subscription is required.")
            }
            PlaybackEvent::Blocked
            | PlaybackEvent::Refused
            | PlaybackEvent::Unavailable { .. }
            | PlaybackEvent::Gated
            | PlaybackEvent::Throttled { .. } => anyhow::bail!(
                "Playback unavailable. Check the connection and account, or choose another track."
            ),
            PlaybackEvent::OutputChanged { .. } => {
                anyhow::bail!("Audio output changed. Press play to resume.")
            }
            _ => {}
        }
        Ok(false)
    }
}
