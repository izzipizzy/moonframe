// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{
    Event, State, account, audio,
    catalog::{self, Page, Song},
    heos,
    library::{self, Library},
    text,
};
use anyhow::{Context as _, Result, ensure};
use music::SignIn;
use serde_json::{Value as V, json};
use std::time::Duration;

impl State {
    pub fn stop(&mut self) {
        self.audio.stop();
        self.heos.stop();
    }
    fn switch(&mut self, service: &str) -> Result<()> {
        ensure!(
            service.is_empty() || catalog::SERVICES.contains(&service),
            "Unknown audio service."
        );
        self.stop();
        self.epoch += 1;
        self.revision += 1;
        self.cancel();
        self.session = None;
        self.audio.connect = None;
        self.audio.roster = Default::default();
        self.audio.device = "local".into();
        self.remote = Library::streaming();
        self.page = Page::new(service);
        self.secret.clear();
        self.collection = None;
        self.provider = account::provider(service);
        if self.provider.is_some() {
            self.auth(None)
        } else if self.streaming() {
            self.browse()
        } else {
            self.lyrics()
        }
        Ok(())
    }
    fn cancel(&mut self) {
        if let Some(p) = &self.provider {
            p.abandon();
        }
        for task in [self.login.take(), self.search.take(), self.covers.take()]
            .into_iter()
            .flatten()
        {
            task.abort();
        }
    }
    pub fn lyrics(&mut self) {
        let Some(song) = self.lib().current().cloned() else {
            return;
        };
        let tx = self.tx.clone();
        let service = self.page.service.clone();
        let serial = self.audio.serial;
        tokio::spawn(async move {
            let _ = tx.send(Event::Lyrics(serial, audio::lyrics(song, service).await));
        });
    }
    pub fn play(&mut self) -> Result<()> {
        self.load(None)
    }
    // Reopening the same song on a different device is not a new play.
    fn load(&mut self, resume_at: Option<f64>) -> Result<()> {
        let song = self
            .lib()
            .current()
            .cloned()
            .context("Choose a song first.")?;
        let factory = if song.source.plays_locally() {
            self.local_provider.playback_factory()
        } else {
            self.session.as_ref().map(|s| s.playback.clone())
        }
        .context("Sign in to play this track.")?;
        self.stop();
        let gain = if self.heos.selected() {
            ensure!(
                self.heos.info["connected"] == true,
                "Wait for the receiver."
            );
            1.0
        } else {
            self.gain()
        };
        let lib = if self.streaming() {
            &self.remote
        } else {
            &self.local
        };
        self.audio.prepare(lib, gain)?;
        self.audio.elapsed = resume_at.unwrap_or_default();
        let serial = self.audio.serial;
        let tx = self.tx.clone();
        if !self.audio.remote() {
            let relay = if self.heos.selected() {
                Some(self.heos.output(tx.clone(), serial)?)
            } else {
                None
            };
            self.audio.start(song, factory, gain, relay, tx.clone());
        }
        self.lyrics();
        if !self.streaming() && resume_at.is_none() {
            self.local.played();
            self.save();
        }
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(45)).await;
            let _ = tx.send(Event::Timeout(serial));
        });
        Ok(())
    }
    fn receiver(&mut self, msg: &V) -> Result<()> {
        if let Some(host) = msg["find"].as_str() {
            if self.heos.info["searching"] == true {
                return Ok(());
            }
            self.heos.info["searching"] = json!(true);
            let tx = self.tx.clone();
            let host = host.to_owned();
            tokio::spawn(async move {
                let _ = tx.send(Event::Found(heos::find(host).await));
            });
        } else if let Some(pid) = msg["choose"].as_str() {
            self.stop();
            self.audio.device = "local".into();
            self.heos.choose(pid, self.receiver_events.clone())?;
        } else {
            match text(msg, "action") {
                "stop" => self.stop(),
                "disconnect" => {
                    self.stop();
                    self.heos.disconnect();
                }
                action => self.heos.action(action, text(msg, "command"))?,
            }
        }
        Ok(())
    }
    fn output(&mut self, m: &V) -> Result<()> {
        if m["settings"] == true {
            open::that_in_background(
                "x-apple.systempreferences:com.apple.Sound-Settings.extension?output",
            );
        } else if let Some(id) = m["select"]["id"].as_str() {
            ensure!(
                self.outputs
                    .iter()
                    .any(|d| d["id"] == id && d["name"] == m["select"]["name"]),
                "The output is no longer available."
            );
            self.output = Some(id.to_owned());
            sound::output::choose_device(self.output.clone());
            if !self.audio.remote() && !self.heos.selected() {
                let at = self.audio.elapsed;
                match self.audio.status {
                    "playing" | "loading" => self.load(Some(at))?,
                    "paused" => {
                        // Release the old output now. Only Play may open the new one.
                        let lines = std::mem::take(&mut self.audio.lines);
                        self.audio.stop();
                        self.audio.status = "paused";
                        self.audio.elapsed = at;
                        self.audio.lines = lines;
                    }
                    _ => {}
                }
            }
        } else {
            let tx = self.tx.clone();
            tokio::spawn(async move {
                let devices = crate::devices().await;
                let _ = tx.send(Event::Outputs(devices));
            });
        }
        Ok(())
    }
    pub fn command(&mut self, m: &V) -> Result<()> {
        if let Some(request) = m.get("heos") {
            return self.receiver(request);
        }
        if let Some(request) = m.get("output") {
            return self.output(request);
        }
        if m["local"] == true {
            return self.switch("");
        }
        if m["connect"] == true {
            return self.switch("Jellyfin");
        }
        if let Some(service) = m["service"].as_str() {
            return self.switch(service);
        }
        if m.get("logout").is_some() {
            let pending = self.login.is_some();
            self.cancel();
            if !pending && let Some(provider) = &self.provider {
                provider.sign_out();
            }
            return self.switch(&self.page.service.clone());
        }
        if m["login"] == true {
            ensure!(
                matches!(self.page.service.as_str(), "Jellyfin" | "Subsonic"),
                "Choose a server."
            );
            let server = text(m, "address").trim().to_owned();
            ensure!(
                catalog::address(&server).is_ok_and(|url| url.query().is_none())
                    && !text(m, "username").trim().is_empty(),
                "Enter a server address and username."
            );
            let password = std::mem::take(&mut self.secret);
            self.auth(Some(SignIn::Credentials {
                server,
                username: text(m, "username").trim().to_owned(),
                password,
            }));
            return Ok(());
        }
        if m["authorize"] == true {
            ensure!(
                !catalog::shelves(&self.page.service).is_empty(),
                "Choose a streaming service."
            );
            self.stop();
            self.remote.saved.order.clear();
            self.auth(Some(if self.page.service == "Spotify" {
                SignIn::Default
            } else {
                SignIn::Secret
            }));
            return Ok(());
        }
        if let Some(id) = m["spotifyDevice"].as_str() {
            ensure!(
                self.audio.devices().iter().any(|d| d["id"] == id),
                "Select an available player."
            );
            self.stop();
            if id != "local" {
                self.heos.disconnect();
            }
            self.audio.device = id.to_owned();
            self.remote.saved.order.clear();
            return Ok(());
        }
        if m["results"] == true {
            self.stop();
            self.remote.saved.order.clear();
            return Ok(());
        }
        if m["direct"] == true {
            ensure!(
                self.page.service == "Direct URL",
                "Choose Direct URL first."
            );
            let song = Song::direct(&std::mem::take(&mut self.secret))
                .map_err(|_| anyhow::anyhow!("Enter an HTTP or HTTPS audio address."))?;
            self.remote = Library::streaming();
            self.remote.add(song);
            self.remote.start(None, false)?;
            return self.play();
        }
        if self.streaming()
            && let Some(offset) = m["offset"].as_u64()
        {
            self.remote.offset = offset as usize;
            self.art();
            return Ok(());
        }
        if self.streaming()
            && (m.get("query").is_some() || m.get("shelf").is_some() || m.get("browse").is_some())
        {
            if let Some(section) = m["section"].as_str().or_else(|| m["shelf"].as_str()) {
                self.page.section = section.into();
                self.page.parent = None;
                self.collection = None;
                self.page.query.clear();
            }
            if let Some(id) = m["collection"].as_str()
                && let Some(song) = self.remote.songs.get(id)
            {
                self.page.parent = Some(text(&song.meta, "server_id").into());
                self.collection = Some(json!([
                    self.page.section.trim_end_matches('s'),
                    song.meta["title"],
                    song.meta["artist"]
                ]));
                self.page.query.clear();
            }
            self.remote.offset = m["browse"].as_u64().unwrap_or_default() as usize;
            if let Some(q) = m["query"].as_str() {
                self.page.query = q.trim().into();
            }
            if m.get("browse").is_some()
                && m.get("section").is_none()
                && m.get("collection").is_none()
            {
                self.art();
            } else if self.login.is_none() {
                self.browse();
            }
            return Ok(());
        }
        if self.streaming() && (m.get("go").is_some() || m.get("scan").is_some()) {
            self.switch("")?;
        }
        if let Some(paths) = m.get("scan") {
            let paths = serde_json::from_value(paths.clone())?;
            let tx = self.tx.clone();
            let local = self.local_provider.clone();
            self.pending += 1;
            tokio::task::spawn_blocking(move || {
                let _ = tx.send(Event::Scan(library::scan(local, paths)));
            });
        } else if self.page.service == "Jellyfin"
            && let Some(id) = m["like"].as_str()
        {
            let session = self.session.as_ref().context("Sign in first.")?;
            let api = session.api.clone();
            let epoch = self.epoch;
            let tx = self.tx.clone();
            let id = id.to_owned();
            let liked = !self.remote.saved.likes.contains(&id);
            let key = self
                .remote
                .songs
                .get(&id)
                .context("Missing track")?
                .source
                .require_provider()?
                .to_owned();
            tokio::spawn(async move {
                let ok = api.set_track_saved(&key, liked).await.is_ok();
                let _ = tx.send(Event::Favorite(epoch, id, liked, ok));
            });
        } else if let Some(key) = m.get("play") {
            if self.page.service == "Spotify" && self.session.is_none() {
                anyhow::bail!("Sign in with Spotify to play full tracks.");
            }
            self.active().start(key.as_str(), m["shuffle"] == true)?;
            self.play()?;
        } else if let Some(key) = m["queueTrack"].as_str() {
            self.active().saved.index = self
                .lib()
                .saved
                .order
                .iter()
                .position(|id| id == key)
                .context("Not in queue")?;
            self.play()?;
        } else if let Some(step) = m["jump"].as_i64() {
            if self.active().advance(step, false) {
                self.play()?;
            }
        } else if m["toggle"] == true {
            if self.heos.waiting() {
                self.stop();
            } else if self.audio.status == "paused"
                && self.audio.player.is_none()
                && !self.audio.remote()
            {
                self.load(Some(self.audio.elapsed))?;
            } else if self.audio.status.is_empty() {
                if self.lib().current().is_none() {
                    self.active().start(None, false)?;
                }
                self.play()?;
            } else {
                self.audio.toggle()?;
            }
        } else if let Some(at) = m["seek"].as_f64() {
            let length = self
                .lib()
                .current()
                .and_then(|song| song.meta["duration"].as_f64())
                .unwrap_or_default();
            if length > 0. && !self.heos.selected() && !self.audio.remote() {
                self.audio.elapsed = at.clamp(0., length);
                if let Some(p) = &self.audio.player {
                    p.seek(Duration::from_secs_f64(self.audio.elapsed));
                }
            }
        } else if let Some(level) = m["volume"]
            .as_f64()
            .or_else(|| m.get("mute").map(|_| self.local.saved.volume))
        {
            if self.heos.selected() {
                if m.get("mute").is_some() {
                    self.heos.action("mute", "")?;
                }
                return Ok(());
            }
            self.audio.muted = m.get("mute").is_some() && !self.audio.muted;
            self.local.saved.volume = level.clamp(0., 100.);
            self.audio.snapshot.volume = self.gain();
            if let Some(p) = &self.audio.player {
                p.set_gain(self.gain());
            }
            if m["dragging"] != true {
                self.save();
            }
        } else if m.get("add").is_none() && (m["prev"] == true || m["next"] == true) {
            if self
                .active()
                .advance(if m["prev"] == true { -1 } else { 1 }, false)
            {
                self.play()?;
            }
        } else {
            self.active().edit(m);
            if !self.streaming() && m.get("dismiss").is_none() {
                self.save();
            }
        }
        Ok(())
    }
}
