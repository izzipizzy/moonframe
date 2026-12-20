// SPDX-License-Identifier: GPL-3.0-or-later
//! Run the real provider with an isolated library and zero output gain.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

struct App {
    process: Child,
    updates: Receiver<Value>,
    _home: tempfile::TempDir,
}

impl App {
    fn open() -> Self {
        let home = tempfile::tempdir().unwrap();
        let mut process = Command::new(env!("CARGO_BIN_EXE_moonwave-audio"))
            .current_dir(std::env::var_os("MOONWAVE_MUSIC").unwrap())
            .env("XDG_STATE_HOME", home.path())
            .env("XDG_CACHE_HOME", home.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (tx, updates) = mpsc::channel();
        let stdout = process.stdout.take().unwrap();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if tx
                    .send(serde_json::from_str(&line.unwrap()).unwrap())
                    .is_err()
                {
                    break;
                }
            }
        });
        let mut app = Self {
            process,
            updates,
            _home: home,
        };
        app.send(json!({"volume": 0}));
        app.wait(|v| v["volume"] == 0.);
        app
    }

    fn send(&mut self, message: Value) {
        writeln!(
            self.process.stdin.as_mut().unwrap(),
            "{}",
            json!({"message": message})
        )
        .unwrap();
    }

    fn wait(&self, ready: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(50);
        loop {
            let state = self
                .updates
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap();
            assert_eq!(state["error"], "");
            if ready(&state) {
                return state;
            }
        }
    }

    fn start(&mut self, id: &Value) -> Value {
        self.send(json!({"play":id}));
        self.wait(|v| v["playing"] == true && v["position"].as_f64().unwrap() > 0.)
    }
}

impl Drop for App {
    fn drop(&mut self) {
        drop(self.process.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(5);
        while matches!(self.process.try_wait(), Ok(None)) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[test]
fn output_change_keeps_paused_position_until_play() {
    let mut app = App::open();
    app.start(&json!("demo:0"));
    app.send(json!({"toggle":true}));
    app.wait(|v| v["playback"] == "paused");
    app.send(json!({"seek":14}));
    app.wait(|v| v["position"].as_f64().unwrap() >= 14.);
    app.send(json!({"output":{"refresh":true}}));
    let state = app.wait(|v| v["outputs"]["current"]["id"].is_string());
    let output = &state["outputs"]["current"];
    // A following volume command is a barrier for the output change, even
    // on hosts with a single output where the selected device is unchanged.
    app.send(json!({"output":{"select":output}}));
    app.send(json!({"mute":true}));
    let paused = app.wait(|v| v["muted"] == true);
    assert_eq!(paused["playback"], "paused");
    assert_eq!(paused["position"], state["position"]);
    app.send(json!({"toggle":true}));
    let resumed = app.wait(|v| v["playing"] == true);
    assert_eq!(resumed["now"]["id"], "demo:0");
    assert!(resumed["position"].as_f64().unwrap() >= 14.);
    app.wait(|v| v["playing"] == true && v["position"].as_f64().unwrap() > 14.);
}

#[test]
fn local_playback_and_source_switch() {
    let mut app = App::open();
    let state = app.start(&json!("demo:0"));
    assert_eq!(state["now"]["title"], "Under Current");
    app.send(json!({"toggle":true}));
    app.wait(|v| v["playback"] == "paused");
    app.send(json!({"seek":14}));
    app.wait(|v| v["position"].as_f64().unwrap() >= 14.);
    app.send(json!({"toggle":true}));
    app.wait(|v| v["playing"] == true && v["position"].as_f64().unwrap() > 14.);
    app.send(json!({"service":"Direct URL"}));
    app.wait(|v| v["remote"] == true && v["playback"] == "" && v["now"]["id"].is_null());
    app.send(json!({"local":true}));
    app.wait(|v| v["remote"] == false && v["now"]["id"] == "demo:0" && v["playing"] == false);
}

#[test]
#[ignore = "requires live public catalogs and streaming audio"]
fn public_sources() {
    let mut app = App::open();
    for name in [
        "Spotify",
        "YouTube Music",
        "Apple Music",
        "Internet Radio",
        "Audius",
    ] {
        app.send(json!({"service":name}));
        let state = app.wait(|v| v["service"] == name && v["busy"] == false);
        assert_eq!(state["authorized"], false);
        let id = &state["rows"][0]["id"];
        assert!(id.is_string(), "Missing tracks for {name}");
        if name != "Spotify" {
            let playing = app.start(id);
            assert_eq!(&playing["now"]["id"], id);
        }
    }
}

#[test]
#[ignore = "requires disposable Jellyfin and Subsonic servers"]
fn library_servers() {
    let root = std::path::PathBuf::from(std::env::var_os("MOONWAVE_SERVER_FIXTURE").unwrap());
    let mut app = App::open();
    for name in ["Jellyfin", "Subsonic"] {
        app.send(json!({"service":name}));
        app.wait(|v| v["service"] == name && v["busy"] == false);
        let address = std::fs::read_to_string(root.join(name)).unwrap();
        assert!(address.starts_with("http://127.0.0.1:"));
        app.send(json!({"secret":std::fs::read_to_string(root.join("pw")).unwrap()}));
        app.send(json!({"login":true,"address":address.trim(),"username":"listener"}));
        app.wait(|v| v["connected"] == true && v["busy"] == false);
        if name == "Jellyfin" {
            for section in ["Albums", "Artists", "Playlists"] {
                app.send(json!({"browse":0,"section":section}));
                let page = app.wait(|v| v["section"] == section && v["busy"] == false);
                let id = page["cards"][0]["id"].as_str().unwrap();
                app.send(json!({"browse":0,"collection":id}));
                let tracks = app.wait(|v| v["collection"].is_array() && v["busy"] == false);
                assert_eq!(tracks["rows"][0]["title"], "Silent River");
            }
        }
        app.send(json!({"section":"Songs","query":"Silent River"}));
        app.wait(|v| v["busy"] == true);
        let results = app.wait(|v| v["busy"] == false && v["rows"][0]["cover"].is_string());
        let track = &results["rows"][0];
        assert_eq!(track["title"], "Silent River");
        app.start(&track["id"]);
        if name == "Jellyfin" {
            app.wait(|v| v["lines"][1]["start_ms"] == 4500);
        }
        app.send(json!({"seek":5}));
        app.wait(|v| v["position"].as_f64().unwrap() > 5.);
        app.send(json!({"toggle":true}));
        app.wait(|v| v["playback"] == "paused");
        app.send(json!({"logout":true}));
        app.wait(|v| v["connected"] == false && v["busy"] == false);
    }
}
