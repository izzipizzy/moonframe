local slider = use "music-slider"
local button = use "icon-button"
local cover = use "record-cover"

type Props = { data: any, width: number, panel: string?, expanded: boolean?, seek: number? }

local function clock(value: number)
	return string.format("%d:%02d", value // 60, math.floor(value) % 60)
end

return component {
	title = "Music transport",
	category = "Controls",
	icon = "skip-forward",
	description = "Playback controls with current track, seek, volume, queue and lyrics.",
	when = "Keep the transport visible while browsing a music library.",
	props = { data = "Playback snapshot", width = "Window width", panel = "Open panel", expanded = "Now playing mode", seek = "Preview position" },
	example = { data = { now = { title = "Daybreak", artist = "Glass Harbour", duration = 48 } }, width = 900 },
	build = function(p: Props)
		local d = p.data
		local song = d.now or {}
		local receiver = d.heos and d.heos.player
		local time = p.seek or d.position or 0
		local length = song.duration or 0
		local accent = song.accent or d.accent or "#82d9ed"
		local wide = p.width >= 930
		local side = if wide then math.clamp(p.width * 0.26, 248, 380) elseif p.width >= 700 then 174 else 76
		local w = math.clamp(p.width - side * 2 - 152, 70, 400)
		return ui.row {
			class = "music-bar", height = 78, shrink = false, align = "center",
			ui.row {
				width = side, align = "center", style = { gap = 10 },
				ui.row { msg = "expand", cover { song = song, side = 44 } },
				side > 100 and ui.column {
					grow = true, style = { gap = 2 },
					msg = if d.remote or not song.album then "expand" else { go = { "Album", song.album, song.artist } },
					ui.text { song.title or "Nothing playing", truncate = true, weight = "medium" },
					ui.text { song.artist or "", class = "music-quiet", truncate = true },
				},
				wide and (not d.remote or d.service == "Jellyfin") and song.id and button { icon = "heart", tooltip = "Like song", active = song.liked, msg = { like = song.id } },
			},
			ui.column {
				grow = true, align = "center", gap = "none",
				ui.row {
					align = "center",
					button { icon = "shuffle", active = d.shuffle, tooltip = "Shuffle", msg = { shuffle = true } },
					button { icon = "skip-back", tooltip = "Previous", msg = { prev = true } },
					button {
						icon = if receiver and d.buffering then "square" elseif d.playing then "pause" else "play",
						tooltip = if receiver and d.buffering then "Cancel HEOS playback" else "Play / pause",
						msg = { toggle = true },
					},
					button { icon = "skip-forward", tooltip = "Next", msg = { next = true } },
					button { icon = if d.loop == "one" then "repeat-1" else "repeat", active = d.loop ~= "off", tooltip = "Repeat", msg = { ["repeat"] = true } },
				},
				ui.row {
					align = "center", style = { gap = 10 },
					ui.text { clock(time), class = "music-quiet" },
					if d.buffering or length == 0 or receiver then ui.row {
						width = w, justify = "center",
						ui.text { if d.buffering then "Buffering…" elseif receiver then "HEOS" elseif song.id then "LIVE" else "Select a stream", class = "music-caption", style = { color = accent } },
					} else slider { width = w, value = time, limit = length, change = { scrub = true }, color = accent },
					length > 0 and ui.text { clock(length), class = "music-quiet" },
				},
			},
			ui.row {
				width = side, align = "center", justify = "end",
				side > 100 and button { icon = "mic-vocal", active = p.panel == "Lyrics", tooltip = "Lyrics", msg = "Lyrics" },
				side > 100 and button { icon = "list-music", active = p.panel == "Queue", tooltip = "Queue", msg = "Queue" },
				receiver and button { icon = "cast", active = true, msg = "heos-panel", tooltip = "HEOS controls" },
				not receiver and button { icon = if d.muted then "volume-x" else "volume-2", tooltip = "Mute", msg = { mute = true } },
				wide and not receiver and slider { width = 110, value = if d.muted then 0 else d.volume or 0, limit = 100, change = { loudness = true }, color = accent },
				button { icon = if p.expanded then "minimize" else "maximize", tooltip = "Now playing", msg = "expand" },
			},
		}
	end,
}
