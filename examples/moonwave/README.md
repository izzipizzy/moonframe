# Moonwave

The macOS app uses Moonframe components for browsing and controls. One Rust
provider owns the library, accounts, playback, audio outputs and HEOS. The
standalone app runs without a Sonora checkout, Spotify Desktop, Python,
Swift tools or an external media player.

Use the palette in the top right to preview and choose a theme. Moonwave
remembers one theme each for light and dark mode. **View → Appearance**
switches modes or follows the system. The sparkle beside the palette
opens Moonframe’s **Make it yours** window.

## Build and run

The build reads a Git archive of [Sonora 0.53.0](https://github.com/sonorahq/sonora/tree/4d21c72b718ab13afd9214fccc2d3de1510687b5)
from `~/code/sonora`. Set `SONORA_SOURCE` to use another checkout containing
that commit. It uses the upstream Rust toolchain and lockfile in an isolated
workspace under `target/moonwave-audio`. The upstream checkout stays untouched.

```sh
scripts/moonwave-audio/build.sh
export MOONFRAME_USER="$HOME/.local/share/moonframe/demo"
just app moonwave --check
just app moonwave
```

To package the profile and Rust executable together, run
`PAYLOAD="$PWD/target/moonwave-audio/payload" just bundle-app moonwave`.
The bundle includes the adapter source, upstream revision, patch and license.
Rebuild the provider after changing its Rust code.

## Sources

- **Local library**. Drop files or folders onto the library, or use ⌘O
  and ⌘⇧O. Import indexes tracks in place using Sonora's scanner. Put
  `song.lrc` next to `song.m4a` for synchronized lyrics. Four demo albums
  are included. Try **Under Current** for timed lyrics.
- **Jellyfin**. Enter the server URL, username and password. Browse songs,
  albums, artists, playlists and favorites. Hearts update the server.
- **Spotify**. Browse public playlists or paste a Spotify track or playlist
  link. Sign in for full search and playback. Moonwave opens Spotify's
  authorization page in the system browser and receives the grant on
  loopback. Use a Premium account for playback. Choose This Mac or an
  available Spotify Connect device. No desktop automation is involved.
- **YouTube Music**. Guest playback starts without signing in. Optional
  sign-in uses Moonwave's temporary authorization window. If the account has
  multiple channels, the first is selected.
- **Apple Music**. Signed-out searches play previews. Full tracks use
  Sonora's Apple provider and require sign-in, a subscription and supported
  content. Apple and YouTube use web views only for account authorization.
- **Internet Radio**. Filter the included SomaFM stations by name or genre.
- **Audius**. Browse trending tracks or search the public, streamable catalog.
- **Subsonic**. Enter a Subsonic or Navidrome server URL and credentials.
- **Direct URL**. Enter an HTTP or HTTPS audio address. Finite audio files
  with a recognized extension and a declared size up to 64 MiB use a
  temporary file for seeking. Live streams use the station decoder.
  Direct HLS supports clear AAC and MPEG-TS audio playlists ending in
  `.m3u8`. Encrypted segments, byte ranges and fragmented MP4 are unsupported.

Use HTTPS for remote servers. Switching sources stops the current track.
Provider accounts are separate from the original Sonora installation.
Moonwave stores the library and accounts under
`$XDG_STATE_HOME/moonframe/moonwave` (default `~/.local/state/moonframe/moonwave`).
If the earlier Moonframe profile already has data under `moonframe/sonora`
and the new folder is absent, Moonwave continues using that folder in place.
Artwork and demo tracks live in `$XDG_CACHE_HOME/moonframe/images/moonwave`
(default under `~/.cache`).

## Playback and outputs

⌘P toggles playback, ⌘← and ⌘→ change tracks, ⌘J toggles the queue, ⌘L
shows lyrics and ⌘⇧F expands Now Playing. Escape returns to browsing.
Use a local song's menu to queue it or add it to a playlist.

For **HEOS**, put the Mac and receiver on the same trusted LAN. Allow local
network access and incoming connections if prompted. Click **HEOS → Find
players** or enter the receiver's private IPv4 address and click **Look up**.
Select the receiver, check its volume, then play a track. Disconnect before
switching back to local playback. Seek is disabled on the live HEOS stream.

The Rust provider discovers players over SSDP and controls the selected
receiver over TCP port 1255. The audio output patch sends decoded stereo
PCM at 44.1 kHz over a temporary HTTP WAV stream. Only the selected receiver
IP can fetch it. Moonwave waits for the receiver to fetch the audio and
confirm playback. If the receiver misses a request, Moonwave offers a new
address every six seconds, up to three attempts in total. Press Stop to
cancel startup. The Mac must remain awake and the app open. Receiver
buffering can delay play and pause. Other Mac audio stays on its own output.

For **AirPlay**, choose an available output in Moonwave. If the speaker is
missing, open Sound Settings and select it under Output. Changes made in
Sound Settings affect other apps too.

## Checks

`scripts/moonwave-audio/build.sh check` runs formatting checks, Clippy and
Rust tests including real WAV decoding through a loopback HEOS stream.
`just types examples/moonwave` checks the Moonframe interface.

`scripts/moonwave-audio/build.sh live` uses an isolated home for public
catalog and playback checks, including guest YouTube Music over the HEOS
socket. To include the server checks, set `MOONWAVE_SERVER_FIXTURE` to an
absolute directory containing `Jellyfin` and `Subsonic` (each holding its
disposable server's HTTP URL on 127.0.0.1), and `pw` (the exact password
for user `listener`). Each server needs a track named **Silent River** with
artwork and at least six seconds of audio. Jellyfin also needs one album,
artist and playlist containing that track, and lyrics with the second
line timed at 4.5 seconds.
