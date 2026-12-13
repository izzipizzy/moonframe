// SPDX-License-Identifier: GPL-3.0-or-later
//! HEOS control and receiver-only, one-track PCM output.
mod stream;

use crate::{Event, Sender, text};
use anyhow::{Context as _, Result, ensure};
use serde_json::{Value as V, json};
use std::net::Ipv4Addr;
use std::time::Duration;
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Instant, timeout, timeout_at};

const TARGET: &str = "urn:schemas-denon-com:device:ACT-Denon:1";
fn lan(host: &str) -> Result<Ipv4Addr> {
    let ip: Ipv4Addr = host.trim().parse()?;
    ensure!(
        ip.is_private() || ip.is_link_local(),
        "Enter a local IPv4 address."
    );
    Ok(ip)
}
async fn lookup(ip: Ipv4Addr) -> Result<Vec<V>> {
    let mut stream = TcpStream::connect((ip, 1255)).await?;
    stream.write_all(b"heos://player/get_players\r\n").await?;
    let reply = crate::wire::line(&mut BufReader::new(stream), &mut Vec::new()).await?;
    let data: V = serde_json::from_str(&reply)?;
    let players = data["payload"].as_array().context("Missing players")?;
    let found = players.iter().filter_map(|p| {
        let pid = p["pid"].as_i64().or_else(|| p["pid"].as_str()?.parse().ok())?;
        let host = lan(text(p, "ip")).ok().or_else(|| (players.len() == 1).then_some(ip))?;
        Some(json!({
            "ip": host, "pid": pid.to_string(), "model": text(p, "model"), "name": text(p, "name")
        }))
    }).collect();
    Ok(found)
}
pub async fn find(host: String) -> Result<Vec<V>> {
    let mut hosts = std::collections::HashSet::new();
    if !host.trim().is_empty() {
        hosts.insert(lan(&host)?);
    } else {
        let socket = UdpSocket::bind("0.0.0.0:0").await?;
        socket.send_to(format!("M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {TARGET}\r\n\r\n").as_bytes(),"239.255.255.250:1900").await?;
        let end = Instant::now() + Duration::from_secs(3);
        let mut buf = [0_u8; 8192];
        while let Ok(Ok((size, peer))) = timeout_at(end, socket.recv_from(&mut buf)).await {
            if let Some(reply) = buf.get(..size)
                && String::from_utf8_lossy(reply)
                    .to_lowercase()
                    .contains(&TARGET.to_lowercase())
                && let Ok(ip) = lan(&peer.ip().to_string())
            {
                hosts.insert(ip);
                if hosts.len() == 16 {
                    break;
                }
            }
        }
    }
    let mut players = vec![];
    for result in futures::future::join_all(
        hosts
            .into_iter()
            .map(|ip| timeout(Duration::from_secs(5), lookup(ip))),
    )
    .await
    {
        if let Ok(Ok(found)) = result {
            players.extend(found);
        }
    }
    players.sort_by_key(|item| text(item, "pid").to_owned());
    players.dedup_by(|a, b| a["pid"] == b["pid"]);
    ensure!(
        !players.is_empty(),
        "No HEOS players found. Check Local Network access or enter the receiver’s IP."
    );
    Ok(players)
}

pub enum Update {
    Status(V),
    Failed,
    Started(u64),
    Stopped(u64),
}
pub struct Receiver {
    pub generation: u64,
    pub info: V,
    pub choices: Vec<V>,
    control: Option<mpsc::UnboundedSender<Control>>,
    stream: Option<JoinHandle<()>>,
}
impl Default for Receiver {
    fn default() -> Self {
        Self {
            generation: 0,
            info: json!({"connected":false,"searching":false}),
            choices: vec![],
            control: None,
            stream: None,
        }
    }
}
impl Receiver {
    pub fn waiting(&self) -> bool {
        self.stream.is_some() && self.info["streaming"] != true
    }
    pub fn selected(&self) -> bool {
        self.control.is_some()
    }
    pub fn choose(&mut self, pid: &str, events: mpsc::Sender<Event>) -> Result<()> {
        let player = self
            .choices
            .iter()
            .find(|p| p["pid"] == pid)
            .context("Unknown HEOS player")?
            .clone();
        let ip = lan(text(&player, "ip"))?;
        let pid = pid.parse::<i64>()?;
        self.disconnect();
        let generation = self.generation;
        self.info["player"] = player;
        let (tx, rx) = mpsc::unbounded_channel();
        self.control = Some(tx);
        tokio::spawn(async move {
            if control(ip, pid, rx, &events, generation).await.is_err() {
                let _ = events.send(Event::Heos(generation, Update::Failed)).await;
            }
        });
        Ok(())
    }
    pub fn update(&mut self, change: &V) {
        if let Some(map) = change.as_object() {
            for (k, v) in map {
                self.info[k] = v.clone();
            }
        }
    }
    pub fn stop(&mut self) {
        if let Some(task) = self.stream.take() {
            task.abort();
            self.info["streaming"] = json!(false);
            if let Some(control) = &self.control {
                let _ = control.send(Control::Action("stop".into()));
            }
        }
    }
    pub fn disconnect(&mut self) {
        self.stop();
        self.control = None;
        self.generation += 1;
        self.info = json!({"connected":false,"searching":false});
    }
    pub fn action(&self, action: &str, cmd: &str) -> Result<()> {
        let command = match action {
            "volume_up" | "volume_down" => action,
            "mute" => {
                if self.info["muted"] == true {
                    "unmute"
                } else {
                    "mute"
                }
            }
            "spotify"
                if self.info["spotify"] == true
                    && matches!(cmd, "next" | "previous" | "play" | "pause") =>
            {
                cmd
            }
            _ => return Ok(()),
        };
        self.control
            .as_ref()
            .context("Select a receiver")?
            .send(Control::Action(command.into()))?;
        Ok(())
    }
    pub fn output(&mut self, events: Sender, serial: u64) -> Result<mpsc::Sender<Vec<u8>>> {
        ensure!(self.info["connected"] == true, "Wait for the receiver.");
        self.stop();
        let ip = lan(text(&self.info["player"], "ip"))?;
        let control = self.control.clone().context("Missing receiver")?;
        let (tx, rx) = mpsc::channel(8);
        control
            .send(Control::Prepare(serial))
            .context("HEOS disconnected")?;
        self.info["spotify"] = json!(false);
        self.stream = Some(tokio::spawn(async move {
            if stream::serve(ip, serial, rx, control).await.is_err() {
                let _ = events.send(Event::Failure(
                    serial,
                    "HEOS couldn’t open the audio stream. Check Local Network access.",
                ));
            }
        }));
        Ok(tx)
    }
}
fn field<'a>(message: &'a str, key: &str) -> Option<&'a str> {
    message
        .split('&')
        .filter_map(|s| s.split_once('='))
        .find_map(|(k, v)| (key == k).then_some(v))
}
// Prepare and stop run on the command thread. A late retry from an aborted
// HTTP task must never restart a cancelled track.
enum Control {
    Action(String),
    Prepare(u64),
    Stream(u64, String),
    Opened(String),
}

#[derive(Default)]
struct Playback {
    serial: u64,
    url: Option<String>,
    opened: bool,
    changed: bool,
    source: Option<u64>,
    progress: bool,
    playing: bool,
    confirmed: bool,
}

impl Playback {
    fn ready(&self) -> bool {
        // A previous song can still be playing when the receiver opens the
        // new URL. Pair the GET with the receiver's change and play events.
        self.opened
            && self.changed
            && self.playing
            && !self.confirmed
            && match self.source {
                Some(1024) => true, // Cinema 60 URL stream
                Some(4) => false,   // Spotify Connect
                _ => self.progress,
            }
    }
}

struct Session {
    pid: i64,
    playback: Option<Playback>,
    deadline: Option<Instant>,
    queries: Vec<&'static str>,
}
impl Session {
    fn release(&mut self) -> Option<u64> {
        let track = self.playback.take()?;
        self.deadline = None;
        Some(track.serial)
    }

    fn command(&mut self, message: Control) -> Option<String> {
        let pid = self.pid;
        match message {
            Control::Prepare(serial) => {
                self.playback = Some(Playback {
                    serial,
                    ..Default::default()
                });
                None
            }
            Control::Stream(serial, url) => {
                let track = self.playback.as_mut()?;
                if track.serial != serial || track.opened {
                    return None;
                }
                track.changed = false;
                track.url = Some(url.clone());
                Some(format!("browse/play_stream?pid={pid}&url={url}"))
            }
            Control::Opened(url) => {
                let track = self.playback.as_mut()?;
                if track.url.as_ref() == Some(&url) {
                    track.opened = true;
                    self.deadline = Some(Instant::now() + Duration::from_secs(15));
                    if track.changed {
                        self.queries.push("player/get_now_playing_media");
                    }
                }
                None
            }
            Control::Action(action) => Some(match action.as_str() {
                "volume_up" | "volume_down" => format!("player/{action}?pid={pid}&step=2"),
                "mute" | "unmute" => {
                    let state = if action == "mute" { "on" } else { "off" };
                    format!("player/set_mute?pid={pid}&state={state}")
                }
                "next" | "previous" => format!("player/play_{action}?pid={pid}"),
                "play" | "pause" => format!("player/set_play_state?pid={pid}&state={action}"),
                "stop" => {
                    let sent = self.playback.as_ref()?.url.is_some();
                    self.release();
                    if !sent {
                        return None;
                    }
                    format!("player/set_play_state?pid={pid}&state=stop")
                }
                _ => return None,
            }),
        }
    }

    fn reply(&mut self, line: &str) -> Result<Option<Update>> {
        let data: V = serde_json::from_str(line)?;
        let header = &data["heos"];
        let name = text(header, "command").trim();
        let message = text(header, "message");
        if field(message, "pid").is_some_and(|p| p.parse::<i64>().ok() != Some(self.pid))
            || message.contains("command under process")
        {
            return Ok(None);
        }
        if header["result"] == "fail" {
            ensure!(
                name != "system/register_for_change_events",
                "HEOS rejected events"
            );
            if name == "browse/play_stream"
                && let Some(url) = self.playback.as_ref().and_then(|p| p.url.as_deref())
                && field(message, "url") == Some(url)
            {
                return Ok(self.release().map(Update::Stopped));
            }
            return Ok(None);
        }
        let mut status = serde_json::Map::new();
        match name {
            "system/register_for_change_events" => {
                self.deadline = None;
                status.insert("connected".into(), json!(true));
            }
            "event/player_now_playing_changed" => {
                if let Some(track) = &mut self.playback
                    && track.url.is_some()
                    && !track.confirmed
                {
                    track.changed = true;
                    track.playing = false;
                    track.source = None;
                    track.progress = false;
                }
                self.queries.push("player/get_now_playing_media");
            }
            "player/get_now_playing_media" => {
                let source = &data["payload"]["sid"];
                let sid = source.as_u64().or_else(|| source.as_str()?.parse().ok());
                let spotify = sid == Some(4);
                if let Some(track) = &mut self.playback {
                    if track.confirmed && spotify {
                        return Ok(self.release().map(Update::Stopped));
                    }
                    if track.opened && track.changed && !track.confirmed {
                        track.source = sid;
                        if !spotify {
                            self.queries.push("player/get_play_state");
                        }
                    }
                }
                status.insert("spotify".into(), json!(self.playback.is_none() && spotify));
            }
            "event/player_now_playing_progress" => {
                // Other HEOS models may use a different source ID.
                if let Some(track) = &mut self.playback
                    && track.opened
                    && track.changed
                    && !track.confirmed
                    && field(message, "cur_pos")
                        .and_then(|n| n.parse::<u64>().ok())
                        .is_some_and(|n| n > 0)
                {
                    track.progress = true;
                    self.queries.push("player/get_play_state");
                }
            }
            // HEOS errors have no URL. An expired request can emit an error
            // even after the next GET. During startup rely on the deadline,
            // the socket, and failures that identify the requested URL.
            "event/player_playback_error"
                if self.playback.as_ref().is_some_and(|p| p.confirmed) =>
            {
                return Ok(self.release().map(Update::Stopped));
            }
            "event/player_state_changed" | "player/get_play_state" | "player/set_play_state" => {
                if let Some(state) = field(message, "state") {
                    if let Some(track) = &mut self.playback
                        && track.opened
                    {
                        if name == "player/set_play_state" {
                            // The stop sent while skipping can return after the new GET.
                            return Ok(None);
                        }
                        if state == "stop" && track.confirmed {
                            return Ok(self.release().map(Update::Stopped));
                        }
                        track.playing = state == "play";
                    }
                    status.insert("spotifyState".into(), json!(state));
                }
            }
            _ => {}
        }
        if let Some(track) = &mut self.playback
            && track.ready()
        {
            track.confirmed = true;
            self.deadline = None;
            return Ok(Some(Update::Started(track.serial)));
        }
        if let Some(level) = field(message, "level").and_then(|s| s.parse::<u32>().ok()) {
            status.insert("level".into(), json!(level));
        }
        if let Some(mute) = field(message, "mute").or_else(|| {
            name.contains("mute")
                .then(|| field(message, "state"))
                .flatten()
        }) {
            status.insert("muted".into(), json!(mute == "on"));
        }
        Ok((!status.is_empty()).then_some(Update::Status(V::Object(status))))
    }
}

async fn control(
    ip: Ipv4Addr,
    pid: i64,
    mut commands: mpsc::UnboundedReceiver<Control>,
    events: &mpsc::Sender<Event>,
    generation: u64,
) -> Result<()> {
    let socket = timeout(Duration::from_secs(5), TcpStream::connect((ip, 1255))).await??;
    let (read, mut write) = socket.into_split();
    let mut reader = BufReader::new(read);
    let mut partial = Vec::new();
    let mut session = Session {
        pid,
        playback: None,
        deadline: Some(Instant::now() + Duration::from_secs(10)),
        queries: vec![
            "player/get_play_state",
            "player/get_now_playing_media",
            "player/get_mute",
            "player/get_volume",
            "system/register_for_change_events",
        ],
    };
    loop {
        let command = if let Some(command) = session.queries.pop() {
            if command.starts_with("system") {
                format!("{command}?enable=on")
            } else {
                format!("{command}?pid={pid}")
            }
        } else {
            let deadline = session.deadline;
            tokio::select! {
                value = commands.recv() => {
                    let Some(value) = value else { break };
                    let Some(command) = session.command(value) else { continue };
                    command
                }
                () = async { if let Some(at) = deadline { tokio::time::sleep_until(at).await } },
                    if deadline.is_some() => {
                        let Some(track) = &session.playback else { anyhow::bail!("HEOS timeout") };
                        let _ = events.send(Event::Failure(track.serial, "The receiver opened the stream but didn’t start playing.")).await;
                        session.deadline = None;
                        continue;
                    },
                line = crate::wire::line(&mut reader, &mut partial) => {
                    if let Some(update) = session.reply(&line?)?
                        && events.send(Event::Heos(generation, update)).await.is_err() {
                        break;
                    }
                    continue;
                }
            }
        };
        timeout(
            Duration::from_secs(4),
            write.write_all(format!("heos://{command}\r\n").as_bytes()),
        )
        .await??;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{
        Event,
        account::Provider,
        audio::Audio,
        catalog::Song,
        heos::{Control, Session, Update, lan, stream::serve},
    };
    use music::TrackId;
    use std::net::Ipv4Addr;
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::sync::mpsc;

    fn session() -> Session {
        Session {
            pid: 1,
            playback: None,
            deadline: None,
            queries: vec![],
        }
    }

    #[test]
    fn stop_cancels_late_retry_and_superseded_open() {
        let mut s = session();
        s.command(Control::Prepare(2));
        assert!(s.command(Control::Action("stop".into())).is_none());
        assert!(s.command(Control::Stream(2, "old".into())).is_none());
        s.command(Control::Prepare(3));
        s.command(Control::Stream(3, "first".into()));
        s.command(Control::Stream(3, "retry".into()));
        s.command(Control::Opened("first".into()));
        assert!(!s.playback.as_ref().unwrap().opened);
        assert!(
            s.command(Control::Action("stop".into()))
                .unwrap()
                .ends_with("state=stop")
        );
        s.command(Control::Prepare(4));
        assert!(s.command(Control::Stream(3, "late".into())).is_none());
        s.command(Control::Opened("retry".into()));
        assert!(!s.playback.as_ref().unwrap().opened);
        assert!(s.deadline.is_none());
    }

    #[test]
    fn playback_requires_new_media_and_play_after_http_request() {
        const CHANGE: &str =
            r#"{"heos":{"command":"event/player_now_playing_changed","message":"pid=1"}}"#;
        const MEDIA: &str = r#"{"heos":{"command":"player/get_now_playing_media","result":"success","message":"pid=1"},"payload":{"sid":1024}}"#;
        const SPOTIFY: &str = r#"{"heos":{"command":"player/get_now_playing_media","result":"success","message":"pid=1"},"payload":{"sid":4}}"#;
        const PLAY: &str =
            r#"{"heos":{"command":"event/player_state_changed","message":"pid=1&state=play"}}"#;
        const STOP: &str =
            r#"{"heos":{"command":"event/player_state_changed","message":"pid=1&state=stop"}}"#;
        const PROGRESS: &str = r#"{"heos":{"command":"event/player_now_playing_progress","message":"pid=1&cur_pos=10000"}}"#;
        let mut s = session();
        s.command(Control::Prepare(12));
        s.command(Control::Stream(12, "current".into()));
        for reply in [PLAY, MEDIA, PROGRESS] {
            assert!(!matches!(s.reply(reply).unwrap(), Some(Update::Started(_))));
        }
        s.command(Control::Opened("current".into()));
        for reply in [
            MEDIA, PLAY, PROGRESS, CHANGE, SPOTIFY, PLAY, PROGRESS, STOP, CHANGE, MEDIA,
        ] {
            assert!(!matches!(
                s.reply(reply).unwrap(),
                Some(Update::Started(_) | Update::Stopped(_))
            ));
        }
        assert!(matches!(s.reply(PLAY).unwrap(), Some(Update::Started(12))));
        assert!(s.deadline.is_none());
        assert!(!matches!(
            s.reply(PROGRESS).unwrap(),
            Some(Update::Started(_))
        ));
        assert!(matches!(s.reply(STOP).unwrap(), Some(Update::Stopped(12))));
    }

    #[test]
    fn expired_request_error_does_not_kill_a_retry() {
        let mut s = session();
        s.command(Control::Prepare(17));
        s.command(Control::Stream(17, "first".into()));
        s.command(Control::Stream(17, "second".into()));
        s.command(Control::Opened("second".into()));
        let error = r#"{"heos":{"command":"event/player_playback_error","message":"pid=1&error=Could Not Download"}}"#;
        for reply in [
            r#"{"heos":{"command":"browse/play_stream","result":"fail","message":"pid=1&url=first"}}"#,
            r#"{"heos":{"command":"event/player_now_playing_changed","message":"pid=1"}}"#,
            r#"{"heos":{"command":"player/get_now_playing_media","result":"success","message":"pid=1"},"payload":{"sid":1024}}"#,
            r#"{"heos":{"command":"player/get_play_state","result":"success","message":"pid=1&state=unknown"}}"#,
            error,
        ] {
            assert!(!matches!(
                s.reply(reply).unwrap(),
                Some(Update::Stopped(_) | Update::Started(_))
            ));
        }
        assert!(s.deadline.is_some());
        let play =
            r#"{"heos":{"command":"event/player_state_changed","message":"pid=1&state=play"}}"#;
        assert!(matches!(s.reply(play).unwrap(), Some(Update::Started(17))));
        assert!(matches!(s.reply(error).unwrap(), Some(Update::Stopped(17))));
    }

    #[test]
    fn receiver_must_be_a_lan_address() {
        for address in [
            "localhost",
            "0.0.0.0",
            "127.0.0.1",
            "1.1.1.1",
            "10.0.0.2\r\nstop",
        ] {
            assert!(lan(address).is_err());
        }
        assert!(lan("192.168.1.20").is_ok());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_decoder_reaches_receiver_socket() {
        let root = tempfile::tempdir().unwrap();
        let source: Provider = Arc::new(local::LocalProvider::new(
            root.path().to_owned(),
            storage::Database::at(root.path().join("library")),
            storage::Cache::at(root.path().join("cache")),
        ));
        let file = root.path().join("tone.wav");
        let mut bytes = crate::audio::wave(44100 * 4 * 3);
        for i in 0..44100 * 3 {
            let sample = (((i as f32) * 0.05).sin() * 1900.) as i16;
            bytes.extend(sample.to_le_bytes());
            bytes.extend(sample.to_le_bytes());
        }
        std::fs::write(&file, bytes).unwrap();
        let song = Song {
            meta: serde_json::json!({"title":"Tone"}),
            art: None,
            source: TrackId::Local(file),
        };
        tokio::time::timeout(
            Duration::from_secs(12),
            receive(song, source.playback_factory().unwrap()),
        )
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires live YouTube Music and a temporary HOME"]
    async fn youtube_music_reaches_receiver_socket() {
        assert!(
            std::env::var_os("HOME")
                .is_some_and(|dir| std::path::Path::new(&dir).ends_with("moonwave-guest-test"))
        );
        rustls::crypto::ring::default_provider()
            .install_default()
            .ok();
        let provider = crate::account::provider("YouTube Music").unwrap();
        assert!(!provider.stored());
        let session = crate::account::session(provider, None)
            .await
            .unwrap()
            .unwrap();
        assert!(!session.authenticated);
        let page = crate::catalog::Page::new("YouTube Music");
        let tracks = page
            .load(&reqwest::Client::new(), Some(session.api))
            .await
            .unwrap();
        let song = tracks.into_iter().next().unwrap();
        tokio::time::timeout(Duration::from_secs(40), receive(song, session.playback))
            .await
            .unwrap();
    }

    async fn receive(song: Song, factory: Arc<dyn music::PlaybackFactory>) {
        let (samples, rx) = mpsc::channel(8);
        let (control, mut commands) = mpsc::unbounded_channel();
        let task = tokio::spawn(serve(Ipv4Addr::LOCALHOST, 1, rx, control));
        let (tx, mut events) = mpsc::unbounded_channel();
        let mut audio = Audio::default();
        audio.start(song, factory, 1., Some(samples), tx);
        let Some(crate::heos::Control::Stream(1, url)) = commands.recv().await else {
            panic!("missing stream")
        };
        let address = reqwest::Url::parse(&url).unwrap();
        let mut tcp =
            tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, address.port().unwrap()))
                .await
                .unwrap();
        tcp.write_all(
            format!("GET {} HTTP/1.1\r\nHost: localhost\r\n\r\n", address.path()).as_bytes(),
        )
        .await
        .unwrap();
        let mut bytes = vec![0_u8; 176400];
        tcp.read_exact(&mut bytes).await.unwrap();
        assert!(bytes.starts_with(b"HTTP/1.1 200"));
        assert!(bytes.windows(4).any(|w| w == b"RIFF"));
        while bytes[2048..].iter().filter(|&&b| b != 0).count() <= 50000 {
            tcp.read_exact(&mut bytes).await.unwrap();
        }
        assert!(std::iter::from_fn(||events.try_recv().ok()).any(|event|matches!(event,Event::Playback(_,e) if matches!(*e,music::PlaybackEvent::Playing{..}))));
        audio.stop();
        task.abort();
    }
}
