// SPDX-License-Identifier: GPL-3.0-or-later
use crate::catalog::Song;
use anyhow::{Result, ensure};
use music::{MusicProvider, TrackId};
use serde::{Deserialize, Serialize};
use serde_json::{Value as V, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const PAGE: usize = 60;
const ALBUMS: &[(&str, &str, &str)] = &[
    (
        "Below the Surface",
        "Glass Harbour",
        "Under Current|Daybreak|Tidal Memory|Sea of Tranquility|Between Islands|Ebb & Flow|Low Pressure|Distant Lights|The Sounding Line|Night Crossing|After the Rain|Drift",
    ),
    ("Luminous", "Ada North", "April|Opal|Endless June|Porcelain"),
    (
        "Sun Signals",
        "Glass Harbour",
        "Solar Wind|Las Palmas|Golden Hour|Corona",
    ),
    (
        "Outer Fields",
        "Soft Focus",
        "Aperture|Northern Sky|White Noise|Parallax",
    ),
];
const COLORS: [&str; 4] = ["#82d9ed", "#f69aca", "#ffb876", "#b6afff"];

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub page: Vec<String>,
    pub lists: BTreeMap<String, Vec<String>>,
    pub likes: Vec<String>,
    pins: Vec<Vec<String>>,
    recent: Vec<String>,
    plays: HashMap<String, u64>,
    pub order: Vec<String>,
    original: Vec<String>,
    pub index: usize,
    pub repeat: String,
    shuffle: bool,
    pub volume: f64,
    files: BTreeMap<String, V>,
}
impl Default for Saved {
    fn default() -> Self {
        let pins: Vec<_> = ALBUMS
            .iter()
            .map(|(album, artist, _)| vec!["Album".into(), (*album).into(), (*artist).into()])
            .collect();
        let order: Vec<_> = (0..12).map(|i| format!("demo:{i}")).collect();
        Self {
            page: pins.first().cloned().unwrap_or_default(),
            pins,
            lists: BTreeMap::new(),
            likes: vec![],
            recent: vec![],
            plays: HashMap::new(),
            original: order.clone(),
            order,
            index: 0,
            repeat: "off".into(),
            shuffle: false,
            volume: 65.,
            files: BTreeMap::new(),
        }
    }
}
#[derive(Default)]
pub struct Library {
    pub saved: Saved,
    pub songs: HashMap<String, Song>,
    pub keys: Vec<String>,
    pub offset: usize,
    pub remote: bool,
    pub groups: bool,
    back: Vec<Vec<String>>,
    forward: Vec<Vec<String>>,
    sort: String,
    reverse: bool,
}
fn toggle<T: PartialEq>(items: &mut Vec<T>, key: T) {
    if items.contains(&key) {
        items.retain(|x| x != &key)
    } else {
        items.insert(0, key)
    }
}
fn group(song: &V, kind: &str) -> Vec<String> {
    let artist = crate::text(song, "artist").to_owned();
    if kind == "Album" {
        vec![kind.into(), crate::text(song, "album").into(), artist]
    } else {
        vec![kind.into(), artist]
    }
}
impl Library {
    pub fn open(root: &Path, cache: &Path) -> Result<Self> {
        let file = root.join("library.json");
        let mut lib = Self::default();
        if file.exists() {
            lib.saved = serde_json::from_slice(&std::fs::read(file)?)?;
        }
        for (i, (album, artist, titles)) in ALBUMS.iter().enumerate() {
            let cover = cache.join(format!("sleeve{i}.jpg"));
            if !cover.exists() {
                std::fs::copy(format!("sleeve{i}.jpg"), &cover)?;
            }
            for (n, title) in titles.split('|').enumerate() {
                let demo = i * 12 + n;
                let id = format!("demo:{demo}");
                let meta = json!({"id":id,"title":title,"artist":artist,"album":album,"duration":48,"cover":cover,"accent":COLORS.get(i),"demo":demo});
                lib.add(Song {
                    meta,
                    source: TrackId::Local(cache.join(format!("demo-{demo}.wav"))),
                    art: None,
                });
            }
        }
        for (key, meta) in lib.saved.files.clone() {
            lib.add(Song {
                meta,
                source: TrackId::Local(key.into()),
                art: None,
            });
        }
        if lib.saved.page.is_empty() {
            lib.saved.page = vec!["Home".into()];
        }
        lib.saved.order.retain(|id| lib.songs.contains_key(id));
        lib.saved.index = lib.saved.index.min(lib.saved.order.len().saturating_sub(1));
        Ok(lib)
    }
    pub fn streaming() -> Self {
        Self {
            remote: true,
            saved: Saved {
                page: vec!["Streaming".into()],
                order: vec![],
                original: vec![],
                pins: vec![],
                ..Saved::default()
            },
            ..Self::default()
        }
    }
    pub fn add(&mut self, song: Song) {
        let key = song.key().to_owned();
        if !self.songs.contains_key(&key) {
            self.keys.push(key.clone())
        }
        self.songs.insert(key, song);
    }
    pub fn import(&mut self, songs: Vec<Song>) {
        for song in songs {
            self.saved
                .files
                .insert(song.key().into(), song.meta.clone());
            self.add(song);
        }
    }
    pub fn current(&self) -> Option<&Song> {
        self.saved
            .order
            .get(self.saved.index)
            .and_then(|k| self.songs.get(k))
    }
    pub fn visit(&mut self, page: Vec<String>) {
        if !page.is_empty() && self.saved.page != page {
            if page.first().map(String::as_str) != Some("Search")
                || self.saved.page.first() != page.first()
            {
                self.back.push(self.saved.page.clone());
            }
            self.forward.clear();
            self.saved.page = page;
        }
        self.reset_sort()
    }
    fn reset_sort(&mut self) {
        self.offset = 0;
        self.sort.clear();
        self.reverse = false;
    }
    pub fn selection(&self) -> Vec<String> {
        let s = &self.saved;
        let kind = s.page.first().map_or("", String::as_str);
        let query = s.page.get(1).cloned().unwrap_or_default().to_lowercase();
        let mut keys = match kind {
            "Playlist" => s
                .page
                .get(1)
                .and_then(|n| s.lists.get(n))
                .cloned()
                .unwrap_or_default(),
            "Recents" => s.recent.clone(),
            "Liked Songs" => s.likes.clone(),
            _ => self
                .keys
                .iter()
                .filter(|id| {
                    self.songs.get(*id).is_some_and(|song| match kind {
                        "Album" | "Artist" => group(&song.meta, kind) == s.page,
                        "Search" => song.matches(&query),
                        _ => true,
                    })
                })
                .cloned()
                .collect(),
        };
        keys.retain(|k| self.songs.contains_key(k));
        if self.sort == "plays" || (kind == "Artist" && self.sort.is_empty()) {
            keys.sort_by_key(|k| std::cmp::Reverse(s.plays.get(k).copied().unwrap_or_default()));
        } else if !self.sort.is_empty() {
            keys.sort_by_cached_key(|k| {
                let value = self.songs.get(k).and_then(|song| song.meta.get(&self.sort));
                (
                    value.and_then(V::as_u64),
                    value.and_then(V::as_str).unwrap_or_default().to_lowercase(),
                )
            });
        }
        if self.reverse {
            keys.reverse();
        }
        keys
    }
    pub fn start(&mut self, id: Option<&str>, shuffle: bool) -> Result<()> {
        let mut keys = self.selection();
        ensure!(
            !self.groups && !keys.is_empty() && id.is_none_or(|id| keys.iter().any(|k| k == id)),
            "Choose a track in this collection."
        );
        self.saved.original = keys.clone();
        self.saved.shuffle = shuffle;
        if shuffle {
            fastrand::shuffle(&mut keys);
        }
        self.saved.index = keys
            .iter()
            .position(|k| Some(k.as_str()) == id)
            .unwrap_or_default();
        self.saved.order = keys;
        Ok(())
    }
    pub fn played(&mut self) {
        if self.remote {
            return;
        }
        if let Some(id) = self.saved.order.get(self.saved.index) {
            self.saved.recent.retain(|k| k != id);
            self.saved.recent.insert(0, id.clone());
            self.saved.recent.truncate(100);
            *self.saved.plays.entry(id.clone()).or_default() += 1;
        }
    }
    pub fn advance(&mut self, step: i64, ended: bool) -> bool {
        let s = &mut self.saved;
        if s.order.is_empty() {
            return false;
        }
        if ended && s.repeat == "one" {
            return true;
        }
        let target = s.index as i64 + step;
        let n = s.order.len() as i64;
        if s.repeat == "all" {
            s.index = target.rem_euclid(n) as usize;
        } else if target >= n {
            return false;
        } else {
            s.index = target.max(0) as usize;
        }
        true
    }
    pub fn edit(&mut self, m: &V) {
        if let Some(go) = m.get("go") {
            match go.as_str() {
                Some("back") => {
                    if let Some(p) = self.back.pop() {
                        self.forward
                            .push(std::mem::replace(&mut self.saved.page, p));
                        self.reset_sort();
                    }
                }
                Some("forward") => {
                    if let Some(p) = self.forward.pop() {
                        self.back.push(std::mem::replace(&mut self.saved.page, p));
                        self.reset_sort();
                    }
                }
                _ => {
                    if let Ok(p) = serde_json::from_value(go.clone()) {
                        self.visit(p);
                    }
                }
            }
        } else if let Some(offset) = m["offset"].as_u64() {
            self.offset = offset as usize;
        } else if let Some(sort) = m["sort"].as_str() {
            self.reverse = self.sort == sort && !self.reverse;
            self.sort = sort.into();
            self.offset = 0;
        } else if let Some(name) = m["create"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.saved.lists.entry(name.into()).or_default();
            self.visit(vec!["Playlist".into(), name.into()]);
        } else {
            let s = &mut self.saved;
            if m.get("pin").is_some() {
                toggle(&mut s.pins, s.page.clone());
            }
            if let Some(id) = m["like"].as_str().filter(|id| self.songs.contains_key(*id)) {
                toggle(&mut s.likes, id.to_owned());
            }
            if let Some(items) = m["list"].as_str().and_then(|n| s.lists.get_mut(n))
                && let Some(id) = m["id"].as_str().filter(|id| self.songs.contains_key(*id))
            {
                toggle(items, id.to_owned());
            }
            if m.get("repeat").is_some() {
                s.repeat = match s.repeat.as_str() {
                    "off" => "all",
                    "all" => "one",
                    _ => "off",
                }
                .into();
            }
            if let Some(key) = m["add"].as_str().filter(|id| self.songs.contains_key(*id)) {
                let pos = if m["next"] == true {
                    (s.index + 1).min(s.order.len())
                } else {
                    s.order.len()
                };
                s.order.insert(pos, key.into());
                s.original = s.order.clone();
            } else if let Some(pos) = m["remove"].as_u64().or_else(|| m["move"].as_u64()) {
                let i = s.index.saturating_add(pos as usize);
                if i > s.index && i < s.order.len() {
                    let key = s.order.remove(i);
                    if m.get("move").is_some() {
                        let j = i
                            .saturating_add_signed(m["delta"].as_i64().unwrap_or_default() as isize)
                            .clamp(s.index + 1, s.order.len());
                        s.order.insert(j, key);
                    }
                    s.original = s.order.clone();
                }
            } else if m.get("clear").is_some() {
                s.order.truncate(s.index + 1);
            } else if m.get("shuffle").is_some() || m.get("reset").is_some() {
                if m.get("shuffle").is_some() {
                    s.shuffle = !s.shuffle;
                }
                if s.shuffle && m.get("reset").is_none() {
                    s.original = s.order.clone();
                    if let Some(rest) = s.order.get_mut(s.index + 1..) {
                        fastrand::shuffle(rest);
                    }
                } else if let Some(i) = s
                    .order
                    .get(s.index)
                    .and_then(|id| s.original.iter().position(|k| k == id))
                {
                    s.order = s.original.clone();
                    s.index = i;
                }
            }
        }
    }
    fn row(&self, key: &str) -> V {
        let Some(song) = self.songs.get(key) else {
            return json!({});
        };
        let mut row = song.meta.clone();
        row["liked"] = json!(self.saved.likes.iter().any(|k| k == key));
        row["plays"] = json!(self.saved.plays.get(key).copied().unwrap_or_default());
        row["lists"] = json!(
            self.saved
                .lists
                .iter()
                .filter(|(_, v)| v.iter().any(|k| k == key))
                .map(|(k, _)| k)
                .collect::<Vec<_>>()
        );
        row
    }
    fn card(&self, page: &[String]) -> V {
        let name = page.get(1).map_or("", String::as_str);
        let kind = page.first().map_or("", String::as_str);
        let song = if kind == "Playlist" {
            self.saved
                .lists
                .get(name)
                .and_then(|v| v.first())
                .and_then(|id| self.songs.get(id))
        } else {
            self.songs
                .values()
                .find(|song| group(&song.meta, kind) == page)
        };
        json!({"page":page,"title":name,"artist":page.get(2).map_or(kind,String::as_str),"cover":song.and_then(|s|s.meta.get("cover")),"accent":song.and_then(|s|s.meta.get("accent"))})
    }
    pub fn view(&self) -> V {
        let s = &self.saved;
        let kind = s.page.first().map_or("", String::as_str);
        let mut keys = self.selection();
        let mut groups = vec![];
        if matches!(kind, "Home" | "Albums" | "Artists") {
            let mut seen = HashSet::new();
            for id in &self.keys {
                if let Some(song) = self.songs.get(id) {
                    let page = group(
                        &song.meta,
                        if kind == "Artists" { "Artist" } else { "Album" },
                    );
                    if seen.insert(page.clone()) {
                        groups.push(page);
                    }
                }
            }
            if kind == "Home" {
                groups.truncate(8);
                if s.recent.is_empty() {
                    keys.truncate(12)
                } else {
                    keys = s.recent.clone()
                }
            }
        } else if kind == "Playlists" {
            groups = s
                .lists
                .keys()
                .map(|n| vec!["Playlist".into(), n.clone()])
                .collect();
        }
        if matches!(kind, "Albums" | "Artists" | "Playlists") {
            keys.clear();
        }
        let rows = |ids: &[String], start: usize, count: usize| {
            ids.iter()
                .skip(start)
                .take(count)
                .map(|k| self.row(k))
                .collect::<Vec<_>>()
        };
        let now = s
            .order
            .get(s.index)
            .map_or_else(|| json!({}), |k| self.row(k));
        let head = keys.first().map_or_else(|| json!({}), |k| self.row(k));
        let duration: u64 = keys
            .iter()
            .filter_map(|k| self.songs.get(k)?.meta["duration"].as_u64())
            .sum();
        let mut cards = groups
            .iter()
            .skip(self.offset)
            .take(PAGE)
            .map(|p| self.card(p))
            .collect::<Vec<_>>();
        let mut visible = rows(&keys, self.offset, PAGE);
        if self.groups {
            cards = std::mem::take(&mut visible);
        }
        json!({"page":s.page,"back":!self.back.is_empty(),"forward":!self.forward.is_empty(),"sort":self.sort,"reverse":self.reverse,
        "cards":cards,"offset":self.offset,"count":keys.len().max(groups.len()),"duration":duration,"rows":visible,"head":head,"now":now,
        "recent":!s.recent.is_empty(),"pins":s.pins.iter().map(|p|self.card(p)).collect::<Vec<_>>(),"pinned":s.pins.contains(&s.page),
        "lists":s.lists.keys().collect::<Vec<_>>(),"queue":rows(&s.order,s.index+1,50),"history":rows(&s.order,s.index.saturating_sub(3),s.index.min(3)),
        "muted":false,"shuffle":s.shuffle,"loop":s.repeat,"accent":head["accent"].as_str().or_else(|| now["accent"].as_str()).unwrap_or(COLORS[0])})
    }
}

pub fn scan(local: Arc<dyn MusicProvider>, mut paths: Vec<PathBuf>) -> Vec<Song> {
    let mut songs = vec![];
    let mut seen = HashSet::new();
    while let Some(path) = paths.pop() {
        if !seen.insert(path.clone()) {
            continue;
        }
        if let Some(files) = local.files_from_folder(&path) {
            paths.extend(files);
            if let Ok(entries) = std::fs::read_dir(&path) {
                paths.extend(
                    entries
                        .flatten()
                        .filter(|f| f.file_type().is_ok_and(|t| t.is_dir()))
                        .map(|f| f.path()),
                );
            }
        } else if path.is_file()
            && let Some(track) = local.track_from_path(&path)
            && let Some(song) = Song::track(&track)
        {
            songs.push(song);
        }
    }
    songs.sort_by(|a, b| a.key().cmp(b.key()));
    songs
}

#[cfg(test)]
mod tests {
    use crate::library::Library;
    use serde_json::json;
    #[test]
    fn queue_and_playlists_round_trip() {
        let mut lib = Library::streaming();
        lib.remote = false;
        for song in crate::catalog::radio("") {
            lib.add(song);
        }
        lib.start(Some("radio:groovesalad"), false).unwrap();
        lib.edit(&json!({"add":"radio:lush","next":true}));
        assert_eq!(lib.view()["queue"][0]["id"], "radio:lush");
        lib.edit(&json!({"move":1,"delta":1}));
        assert_eq!(lib.view()["queue"][1]["id"], "radio:lush");
        lib.edit(&json!({"remove":2}));
        lib.edit(&json!({"create":"Favorites"}));
        lib.edit(&json!({"list":"Favorites","id":"radio:lush"}));
        lib.edit(&json!({"like":"radio:lush"}));
        lib.edit(&json!({"pin":true}));
        lib.saved = serde_json::from_slice(&serde_json::to_vec(&lib.saved).unwrap()).unwrap();
        assert_eq!(lib.view()["rows"][0]["liked"], true);
        assert_eq!(lib.view()["pinned"], true);
        lib.start(None, false).unwrap();
        assert!(!lib.advance(1, true));
        lib.edit(&json!({"repeat":true}));
        assert!(lib.advance(1, true));
        assert_eq!(lib.current().unwrap().key(), "radio:lush");
    }
    #[test]
    fn direct_stream_address_is_private() {
        let mut lib = Library::streaming();
        lib.add(
            crate::catalog::Song::direct("https://example.org/private?token=test-secret").unwrap(),
        );
        lib.start(None, false).unwrap();
        assert!(!lib.view().to_string().contains("test-secret"));
        assert!(crate::catalog::Song::direct("file:///etc/hosts").is_err());
        assert!(crate::catalog::Song::direct("https://name:password@example.org").is_err());
    }
}
