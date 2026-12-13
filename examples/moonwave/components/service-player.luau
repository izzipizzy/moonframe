local slider = use "music-slider"
local cover = use "record-cover"
local button = use "icon-button"
local spotify_output = use "spotify-output"

type Props = { data: any, width: number, query: string, login: boolean?, seek: number? }

local function label(song: any, active: boolean?, accent: string?)
	return ui.column {
		grow = true, style = { gap = 2 },
		ui.text { song.title, weight = "semibold", truncate = true, style = { color = if active then accent else "foreground" } },
		ui.text { song.artist, class = "music-quiet", truncate = true },
	}
end

local function catalogue(d: any, width: number, accent: string)
	local rows: { any } = {}
	local songs = d.rows
	local featured = if d.now.id or d.searched or #songs < 6 then 0 else math.clamp(math.floor(width / 172), 2, 6)
	if d.busy or #songs == 0 then
		table.insert(rows, ui.row {
			class = "music-tools",
			ui.text { if d.busy then "Loading tracks…" elseif d.service == "Spotify" and not d.authorized
				then "No matches in this playlist. Paste a Spotify link or connect for catalogue search."
				else "No tracks found. Try a different search.", class = "music-quiet" },
		})
	elseif featured > 0 then
		local cards: { any } = {}
		local side = math.floor((width - 56 - (featured - 1) * 16) / featured)
		for i = 1, featured do
			local song = songs[i]
			table.insert(cards, ui.column {
				width = side, class = "music-tap", shrink = false, msg = { play = song.id }, style = { gap = 9 },
				cover { song = song, side = side },
				label(song),
			})
		end
		table.insert(rows, ui.row { shrink = false, style = { padding = { 8, 24, 22, 24 }, gap = 16 }, table.unpack(cards) })
	end
	if not d.busy and #songs > 0 then
		local wide = width >= 670
		local album = math.floor(width * 0.3)
		table.insert(rows, ui.row {
			height = 36, align = "center", class = "music-track", shrink = false, style = { padding = { 0, 24 } },
			ui.row { width = 22, ui.text { "#", class = "music-caption" } },
			ui.row { grow = true, ui.text { "Title", class = "music-caption" } },
			wide and ui.row { width = album, ui.text { "Album", class = "music-caption" } },
			ui.row { width = 48, justify = "end", style = { color = "muted-foreground" }, ui.icon { name = "clock", size = "small" } },
		})
		for i = featured + 1, #songs do
			local song = songs[i]
			local active = d.now.id == song.id
			table.insert(rows, ui.row {
				align = "center", shrink = false, height = 60, class = "music-track",
				style = { padding = { 0, 24 }, background = if active then accent .. "/8" else nil },
				msg = { play = song.id },
				ui.row {
					width = 22, style = { color = if active then accent else "muted-foreground" },
					if active then ui.icon "audio-lines" else ui.text { tostring(i), class = "music-quiet" },
				},
				cover { song = song, side = 40 },
				label(song, active, accent),
				wide and ui.row { width = album, ui.text { song.album or "", class = "music-quiet", truncate = true } },
				ui.row { width = 48, justify = "end", ui.text { song.length or "", class = "music-quiet" } },
			})
		end
	end
	return ui.column {
		grow = true, scroll = true, gap = "none",
		scroll_to = { y = 0, seq = d.service .. d.section .. tostring(d.revision) }, table.unpack(rows),
	}
end

local function playing(d: any, width: number, accent: string, solo: boolean, seek: number?)
	local song = d.now
	local up: { any } = {}
	for i, track in d.queue do
		if i > 5 then break end
		table.insert(up, ui.row {
			height = 50, align = "center", shrink = false, msg = { queueTrack = track.id }, class = "music-tap",
			cover { song = track, side = 34 }, label(track),
		})
	end
	local playingNow = d.playback == "playing"
	local native = d.device == "local" and not (d.heos and d.heos.player)
	local elapsed = math.floor(seek or d.elapsed or 0)
	return ui.column {
		width = if solo then nil else width, grow = solo, shrink = false,
		style = { padding = 16, gap = 12, gradient = `160deg, {accent}/9, secondary` },
		ui.row {
			align = "center", shrink = false, ui.text { d.deviceName or "Now playing", weight = "semibold", truncate = true }, ui.spacer(),
			button { icon = "x", msg = { results = true }, tooltip = "Stop and close player" },
		},
		ui.row { justify = "center", shrink = false, cover { song = song, side = math.min(216, width - 36) } },
		ui.column {
			shrink = false, style = { gap = 3 },
			ui.text { song.title, weight = "bold", truncate = true, style = { font_size = 18 } },
			ui.text { song.artist, truncate = true, style = { color = "muted-foreground" } },
		},
		native and ui.row {
			align = "center", justify = "center", shrink = false,
			ui.text { string.format("%d:%02d", elapsed // 60, elapsed % 60), class = "music-quiet" },
			slider { width = math.max(80, width - 140), value = elapsed, limit = song.duration or 0, change = { scrub = true }, color = accent },
			ui.text { song.length or "", class = "music-quiet" },
		},
		ui.row {
			justify = "center", align = "center", shrink = false, style = { gap = 20 },
			button { icon = "skip-back", msg = { prev = true }, tooltip = "Previous", disabled = not d.canPrev },
			ui.row {
				width = 40, height = 40, align = "center", justify = "center", msg = if d.playback == "loading" then nil else { toggle = true },
				style = { background = accent, radius = 20, color = "service-ink" },
				ui.icon { name = if d.playback == "loading" then "ellipsis" elseif playingNow then "pause" else "play" },
			},
			button { icon = "skip-forward", msg = { next = true }, tooltip = "Next", disabled = not d.canNext },
		},
		native and ui.row {
			align = "center", justify = "center", shrink = false,
			ui.icon { name = "volume-2", size = "small" },
			slider { width = 130, value = if d.muted then 0 else d.volume or 0, limit = 100, change = { loudness = true }, color = accent },
		},
		#up > 0 and ui.text { "Up next", class = "music-caption" },
		ui.column { grow = true, scroll = true, gap = "none", table.unpack(up) },
	}
end

return component {
	title = "Service player",
	category = "Content",
	icon = "headphones",
	description = "A native music catalogue with artwork, a track list and a persistent player.",
	when = "Browse streaming music and change collections without interrupting playback.",
	props = { data = "Streaming snapshot", width = "Available width", query = "Search text", login = "Show Spotify sign-in", seek = "Preview position" },
	example = { data = { service = "Spotify", now = {}, rows = {}, revision = 0, shelves = {}, section = "" }, width = 800, query = "" },
	build = function(p: Props)
		local d = p.data
		local spotify = d.service == "Spotify"
		local accent = if spotify then "spotify" elseif d.service == "YouTube Music" then "youtube" else "apple"
		local tabs: { any } = {}
		for _, shelf in d.shelves do
			local active = d.section == shelf and not d.searched
			table.insert(tabs, ui.row {
				height = 30, align = "center", shrink = false, class = "music-tap", msg = { shelf = shelf },
				style = { padding = { 0, 12 }, radius = 16, background = if active then accent else "foreground/5",
					color = if active then "service-ink" else "foreground" },
				ui.text { shelf, weight = "medium", style = { font_size = 12 } },
			})
		end
		local solo = p.width < 600
		local panel = if solo then p.width else math.clamp(math.floor(p.width * 0.37), 356, 460)
		local content = if d.now.id then p.width - panel else p.width
		return ui.column {
			grow = true, gap = "none", class = "music-sheet",
			ui.column {
				shrink = false, style = { padding = { 20, 24, 12, 24 }, gap = 16, gradient = `155deg, {accent}/9, card` },
				ui.row {
					align = "center", shrink = false, style = { gap = 10 },
					ui.text { d.service, class = "music-heading" },
					p.width > 850 and ui.spacer(),
					ui.row {
						width = if p.width > 850 then 380 else nil, grow = p.width <= 850, align = "center", gap = "none",
						ui.input { grow = true, id = "service-search", value = p.query,
							placeholder = if spotify and not d.authorized then "Filter playlist or paste a Spotify link" else "Search songs and artists",
							change = "query", submit = "stream" },
						button { icon = "search", msg = "stream", tooltip = "Search" },
					},
					if not d.authorized or d.authorizing then ui.row {
						align = "center", class = "music-action", shrink = false, style = { background = accent, color = "service-ink" },
						msg = if d.authorizing then { logout = true } else { authorize = true },
						ui.text { if d.authorizing then "Cancel" elseif p.width < 780 or not spotify then "Sign in" else "Sign in with Spotify", weight = "semibold" },
						tooltip = "Sign in to " .. d.service,
					} elseif spotify then ui.row {
						align = "center", class = "music-nav", shrink = false, selected = p.login,
						ui.icon { name = "speaker", size = "small" },
						ui.text { if p.width < 700 then "Connect" else d.deviceName or "Spotify Connect", class = "music-caption", truncate = true },
						tooltip = "Spotify account and playback devices",
						msg = "spotify-account",
					} else ui.row { class = "music-nav", msg = { logout = true }, ui.text { "Sign out", class = "music-caption" } },
				},
				d.authorizing and ui.text { "Connecting to " .. d.service .. "…", class = "music-quiet" },
				d.service == "Apple Music" and not d.authorized and not d.authorizing and ui.text { "Previews · Sign in for full tracks.", class = "music-quiet" },
				spotify and p.login and d.authorized and spotify_output { data = d },
				not (d.now.id and solo) and ui.row { height = 32, scroll = "x", align = "center", shrink = false, table.unpack(tabs) },
			},
			ui.row {
				grow = true, gap = "none",
				not (d.now.id and solo) and catalogue(d, content, accent),
				d.now.id and playing(d, panel, accent, solo, p.seek),
			},
		}
	end,
}
