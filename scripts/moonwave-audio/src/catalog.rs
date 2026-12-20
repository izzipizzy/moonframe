// SPDX-License-Identifier: GPL-3.0-or-later
use crate::text;
use anyhow::{Context as _, Result, ensure};
use music::{MusicApi, Track, TrackId};
use reqwest::{Client, Url};
use serde_json::{Value as V, json};
use std::path::Path;
use std::sync::Arc;

pub const SERVICES: &[&str] = &[
    "Jellyfin",
    "Spotify",
    "YouTube Music",
    "Apple Music",
    "Internet Radio",
    "Audius",
    "Subsonic",
    "Direct URL",
];
const PLAYLISTS: &[(&str, &str)] = &[
    ("Top 50 Global", "37i9dQZEVXbMDoHDwVN2tF"),
    ("Top 50 USA", "37i9dQZEVXbLRQDuF5jeBp"),
    ("Today’s Top Hits", "37i9dQZF1DXcBWIGoYBM5M"),
    ("RapCaviar", "37i9dQZF1DX0XUsuxWHRQd"),
    ("Peaceful Piano", "37i9dQZF1DX4sWSpwq3LiO"),
    ("Rock Classics", "37i9dQZF1DWXRqgorJj26U"),
];
pub fn shelves(service: &str) -> Vec<&'static str> {
    match service {
        "Spotify" => PLAYLISTS.iter().map(|p| p.0).collect(),
        "YouTube Music" => vec![
            "New releases",
            "Indie pop",
            "Jazz",
            "Classical",
            "Electronic",
            "Hip-hop",
        ],
        "Apple Music" => vec![
            "Top songs",
            "Alternative",
            "Jazz",
            "Classical",
            "Electronic",
            "R&B",
        ],
        _ => vec![],
    }
}

#[derive(Clone)]
pub struct Song {
    pub meta: V,
    pub source: TrackId,
    pub art: Option<String>,
}
impl Song {
    pub fn key(&self) -> &str {
        text(&self.meta, "id")
    }
    pub fn matches(&self, q: &str) -> bool {
        ["title", "artist", "album"]
            .iter()
            .any(|k| text(&self.meta, k).to_lowercase().contains(q))
    }
    fn new(
        id: &str,
        title: &str,
        artist: &str,
        album: &str,
        duration: u64,
        art: Option<&str>,
    ) -> Self {
        Self {
            source: TrackId::Provider(id.into()),
            art: art.map(String::from),
            meta: json!({"id":format!("server:{id}"),"server_id":id,"title":title,"artist":artist,"album":album,"duration":duration,
    "length":format!("{}:{:02}",duration/60,duration%60),"accent":"#82d9ed"}),
        }
    }
    pub fn track(track: &Track) -> Option<Self> {
        let source = track.id.as_ref()?;
        let id = source.provider().or_else(|| source.local()?.to_str())?;
        let mut song = Self::new(
            id,
            &track.name,
            &track.artists,
            &track.album,
            track.duration.as_secs(),
            track.cover.as_deref(),
        );
        song.source = source.clone();
        if source.is_local() {
            song.meta["id"] = json!(id);
            song.meta["cover"] = json!(
                song.art
                    .take()
                    .map(|s| s.trim_start_matches("file://").to_owned())
            );
        }
        Some(song)
    }
    fn group(id: &str, title: &str, name: &str, cover: Option<&str>, section: &str) -> Self {
        let mut song = Self::new(id, title, name, "", 0, cover);
        song.meta["page"] = json!([section.trim_end_matches('s')]);
        song
    }
    pub fn direct(url: &str) -> Result<Self> {
        let address = address(url)?;
        let mut song = Self::new(
            &format!("{:032x}", fastrand::u128(..)),
            address.host_str().unwrap_or_default(),
            "Direct stream",
            "URL",
            0,
            None,
        );
        song.source = TrackId::Station(address.to_string());
        song.meta["direct"] = json!(true);
        Ok(song)
    }
}
pub fn address(raw: &str) -> Result<Url> {
    let url = Url::parse(raw.trim()).context("Invalid address")?;
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.host_str().is_some()
            && url.fragment().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && url.port() != Some(0),
        "Use an HTTP or HTTPS address without embedded credentials."
    );
    Ok(url)
}
pub fn radio(query: &str) -> Vec<Song> {
    [
        ("groovesalad", "Groove Salad", "Ambient · Downtempo"),
        ("dronezone", "Drone Zone", "Atmospheric · Ambient"),
        ("indiepop", "Indie Pop Rocks!", "Indie · Pop"),
        ("secretagent", "Secret Agent", "Lounge · Spy jazz"),
        ("defcon", "DEF CON Radio", "Electronic · IDM"),
        ("lush", "Lush", "Vocal · Electronica"),
        ("beatblender", "Beat Blender", "Deep house · Downtempo"),
        ("spacestation", "Space Station Soma", "Ambient · Space"),
    ]
    .into_iter()
    .map(|(id, title, genre)| {
        let mut song = Song::new(
            id,
            title,
            genre,
            "SomaFM",
            0,
            Some(&format!("https://api.somafm.com/logos/256/{id}256.png")),
        );
        song.source = TrackId::Station(format!("https://ice6.somafm.com/{id}-128-mp3"));
        song.meta["id"] = json!(format!("radio:{id}"));
        song
    })
    .filter(|s| s.matches(&query.to_lowercase()))
    .collect()
}

#[derive(Clone, Default)]
pub struct Page {
    pub service: String,
    pub query: String,
    pub section: String,
    pub parent: Option<String>,
}
impl Page {
    pub fn new(service: &str) -> Self {
        Self {
            service: service.to_owned(),
            section: shelves(service)
                .first()
                .copied()
                .unwrap_or("Songs")
                .to_owned(),
            ..Self::default()
        }
    }
    pub fn grouped(&self) -> bool {
        self.parent.is_none() && matches!(self.section.as_str(), "Albums" | "Artists" | "Playlists")
    }
    pub async fn load(&self, client: &Client, api: Option<Arc<dyn MusicApi>>) -> Result<Vec<Song>> {
        let q = self.query.trim();
        let section = self.section.as_str();
        match self.service.as_str() {
            "Internet Radio" => return Ok(radio(q)),
            "Audius" => return audius(client, q).await,
            "Apple Music" if api.is_none() => {
                return apple_preview(client, if q.is_empty() { section } else { q }).await;
            }
            "Spotify" => return spotify(client, api, q, section).await,
            _ => {}
        }
        let api = api.context("Sign in first")?;
        if self.grouped() {
            let mut rows: Vec<_> = match section {
                "Albums" => api
                    .all_albums()
                    .await?
                    .iter()
                    .map(|a| {
                        Song::group(
                            a.id.as_str(),
                            &a.name,
                            &a.artists,
                            a.cover.as_deref(),
                            section,
                        )
                    })
                    .collect(),
                "Artists" => api
                    .all_artists()
                    .await?
                    .iter()
                    .map(|a| {
                        Song::group(
                            a.id.as_str(),
                            &a.name,
                            "Artist",
                            a.cover.as_deref(),
                            section,
                        )
                    })
                    .collect(),
                _ => api
                    .playlists()
                    .await?
                    .iter()
                    .map(|p| {
                        Song::group(
                            p.id.as_str(),
                            &p.name,
                            &p.owner,
                            p.cover.as_deref(),
                            section,
                        )
                    })
                    .collect(),
            };
            rows.retain(|r| r.matches(&q.to_lowercase()));
            return Ok(rows);
        }
        let tracks = match (section, self.parent.as_deref()) {
            ("Albums", Some(id)) => api.album_tracks(id).await?,
            ("Artists", Some(id)) => api.artist_tracks(id).await?,
            ("Playlists", Some(id)) => api.playlist_tracks(id).await?,
            ("Favorites", _) => api.saved_tracks().await?,
            _ if !q.is_empty() => api.search(q).await?,
            _ if !shelves(&self.service).is_empty() => api.search(section).await?,
            _ => api.all_tracks().await?,
        };
        let mut songs: Vec<_> = tracks.iter().filter_map(Song::track).collect();
        if self.service == "Jellyfin" {
            let likes = if section == "Favorites" {
                tracks
            } else {
                api.saved_tracks().await.unwrap_or_default()
            };
            let ids: std::collections::HashSet<_> =
                likes.iter().filter_map(Track::provider_id).collect();
            for song in &mut songs {
                song.meta["favorite"] = json!(ids.contains(text(&song.meta, "server_id")));
            }
            if section == "Favorites" {
                songs.retain(|s| s.matches(&q.to_lowercase()));
            }
        }
        Ok(songs)
    }
}

async fn audius(client: &Client, q: &str) -> Result<Vec<Song>> {
    let method = if q.is_empty() { "trending" } else { "search" };
    let mut req = client
        .get(format!("https://api.audius.co/v1/tracks/{method}"))
        .query(&[("limit", "30"), ("app_name", "Moonframe")]);
    if !q.is_empty() {
        req = req.query(&[("query", q)]);
    }
    let data: V = req.send().await?.error_for_status()?.json().await?;
    Ok(data["data"]
        .as_array()
        .context("Invalid tracks")?
        .iter()
        .filter_map(|item| {
            if item["is_available"] != true
                || item["is_streamable"] != true
                || item["is_stream_gated"] == true
                || item["access"]["stream"] != true
            {
                return None;
            }
            let id = item["id"].as_str()?;
            if !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return None;
            }
            let mut song = Song::new(
                id,
                text(item, "title"),
                text(&item["user"], "name"),
                text(item, "genre"),
                item["duration"].as_u64().unwrap_or_default(),
                item["artwork"]["480x480"].as_str(),
            );
            song.source = TrackId::Station(format!(
                "https://api.audius.co/v1/tracks/{id}/stream?app_name=Moonframe"
            ));
            Some(song)
        })
        .collect())
}
async fn apple_preview(client: &Client, q: &str) -> Result<Vec<Song>> {
    let reply: V = client
        .get("https://itunes.apple.com/search")
        .query(&[
            ("term", q),
            ("entity", "song"),
            ("country", "us"),
            ("limit", "30"),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(reply["results"]
        .as_array()
        .context("Invalid Apple response")?
        .iter()
        .filter_map(|item| {
            let url = item["previewUrl"].as_str()?;
            let mut song = Song::new(
                &item["trackId"].as_u64()?.to_string(),
                text(item, "trackName"),
                text(item, "artistName"),
                text(item, "collectionName"),
                30,
                Some(&text(item, "artworkUrl100").replace("100x100", "300x300")),
            );
            song.source = TrackId::Station(url.into());
            Some(song)
        })
        .collect())
}
fn link(query: &str) -> Option<(&str, &str)> {
    let rest = query
        .strip_prefix("spotify:")
        .or_else(|| query.strip_prefix("https://open.spotify.com/"))?;
    let mut parts = rest.split(['/', ':', '?']);
    let mut kind = parts.next()?;
    if kind.starts_with("intl-") {
        kind = parts.next()?
    }
    let id = parts.next()?;
    (matches!(kind, "playlist" | "track")
        && id.len() == 22
        && id.bytes().all(|b| b.is_ascii_alphanumeric()))
    .then_some((kind, id))
}
async fn spotify(
    client: &Client,
    api: Option<Arc<dyn MusicApi>>,
    q: &str,
    shelf: &str,
) -> Result<Vec<Song>> {
    let selected = link(q);
    let (kind, id) = selected.unwrap_or((
        "playlist",
        PLAYLISTS
            .iter()
            .find(|p| p.0 == shelf)
            .context("Unknown playlist")?
            .1,
    ));
    if let Some(api) = api {
        let tracks = if selected.is_none() && !q.is_empty() {
            api.search(q).await?
        } else if kind == "track" {
            vec![api.track(id).await?]
        } else {
            api.playlist_tracks(id).await?
        };
        return Ok(tracks.iter().filter_map(Song::track).collect());
    }
    use base64::Engine as _;
    let page = client
        .get(format!("https://open.spotify.com/{kind}/{id}"))
        .header("Accept-Language", "en-US")
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let encoded = page
        .split_once("id=\"initialState\"")
        .and_then(|(_, s)| s.split_once('>'))
        .and_then(|(_, s)| s.split_once('<'))
        .context("No public metadata")?
        .0;
    let bytes = base64::engine::general_purpose::STANDARD.decode(encoded)?;
    let data: V = serde_json::from_slice(&bytes)?;
    let item = &data["entities"]["items"][format!("spotify:{kind}:{id}")];
    if kind == "track" {
        let album = &item["albumOfTrack"];
        return Ok(vec![Song::new(
            id,
            text(item, "name"),
            text(&item["firstArtist"]["items"][0]["profile"], "name"),
            text(album, "name"),
            item["duration"]["totalMilliseconds"]
                .as_u64()
                .unwrap_or_default()
                / 1000,
            album["coverArt"]["sources"][0]["url"].as_str(),
        )]);
    }
    let mut rows = vec![];
    for row in item["content"]["items"]
        .as_array()
        .context("Missing songs")?
    {
        let t = &row["itemV3"]["data"];
        let Some(("track", key)) = link(text(t, "uri")) else {
            continue;
        };
        let identity = &t["identityTrait"];
        if identity.is_null() {
            continue;
        }
        let artists = identity["contributors"]["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|a| text(a, "name"))
            .collect::<Vec<_>>()
            .join(", ");
        let song = Song::new(
            key,
            text(identity, "name"),
            &artists,
            text(&identity["contentHierarchyParent"]["identityTrait"], "name"),
            t["consumptionExperienceTrait"]["duration"]["seconds"]
                .as_u64()
                .unwrap_or_default(),
            t["visualIdentityTrait"]["squareCoverImage"]["image"]["sources"][0]["url"].as_str(),
        );
        if selected.is_some() || song.matches(&q.to_lowercase()) {
            rows.push(song)
        }
    }
    Ok(rows)
}
pub async fn artwork(client: &Client, url: &str, cache: &Path) -> Result<String> {
    let hash = ring::digest::digest(&ring::digest::SHA256, url.as_bytes());
    let name: String = hash.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    let path = cache.join(format!("{name}.jpg"));
    if !path.is_file() {
        let mut response = client.get(address(url)?).send().await?.error_for_status()?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(bytes.len() + chunk.len() < 8_000_000, "Cover too large");
            bytes.extend_from_slice(&chunk);
        }
        let temp = path.with_extension(format!("{}.tmp", fastrand::u64(..)));
        tokio::fs::write(&temp, bytes).await?;
        tokio::fs::rename(temp, &path).await?;
    }
    Ok(path.to_string_lossy().into_owned())
}
