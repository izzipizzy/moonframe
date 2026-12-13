local audio_output = use "audio-output"
local button = use "icon-button"
local cover = use "record-cover"
local heos_panel = use "heos"
local lyrics = use "timed-lyrics"
local tracks = use "track-table"
local service_player = use "service-player"
local transport = use "transport"

local function details(song: any, active: boolean?)
	return ui.column {
		grow = true, style = { gap = 1 },
		ui.text { song.title or "", truncate = true, weight = "medium", style = { color = if active then "accent" else "foreground" } },
		ui.text { song.artist or "", truncate = true, class = "music-quiet" },
	}
end

local function sidebar(d: any)
	local rows: { any } = {}
	local function link(icon: any, name: string, msg: any?)
		table.insert(rows, ui.row {
			class = "music-nav", align = "center", shrink = false,
			selected = d.page[1] == name or d.service == name, msg = if d.service == name then nil else msg or { go = { name } },
			ui.icon { name = icon }, ui.text { name },
		})
	end
	local function label(title: string)
		table.insert(rows, ui.row { style = { padding = { 16, 10, 4, 10 } }, ui.text { title, class = "music-caption" } })
	end
	if d.remote then
		link("hard-drive", "Local library", { ["local"] = true })
		label("Streaming")
		for _, service in d.services do
			link(if service == d.service then "circle-check" else "radio",
				service, { service = service })
		end
		if d.connected and not d.catalogue and d.service ~= "Audius" then
			link("log-out", "Sign out", { logout = true })
		end
	else
		link("house", "Home")
		link("search", "Search", "search")
		link("history", "Recents")
		label("Library")
		link("music", "Songs")
		link("disc-3", "Albums")
		link("user-round", "Artists")
		link("list-music", "Playlists")
		link("heart", "Liked Songs")
		label("Pinned")
		for _, item in d.pins do
			local selected = d.page[2] == item.title and d.page[1] == item.page[1]
			table.insert(rows, ui.row {
				class = "music-nav", align = "center", shrink = false, selected = selected, msg = { go = item.page },
				cover { side = 36, song = item, round = item.page[1] == "Artist" },
				details({ title = item.title, artist = item.page[1] }),
			})
		end
	end
	return ui.column {
		width = 208, shrink = false, class = "music-rail",
		ui.column { grow = true, scroll = true, scrollbar = false, gap = "none", table.unpack(rows) },
		not d.remote and ui.row {
			class = "music-nav", align = "center", msg = "folder",
			ui.icon "folder-plus", ui.text { "Import folder" },
		},
		not d.remote and ui.row {
			class = "music-nav", align = "center", msg = { connect = true }, tooltip = "Radio, music servers and direct streams",
			ui.icon "radio", ui.text { "Streaming" },
		},
	}
end

local function hero(d: any, width: number)
	local page = d.collection or d.page
	local kind, title = page[1], page[2]
	local song = d.head
	local artist = kind == "Artist"
	local active = d.now.id and (if kind == "Album" then d.now.album == title and d.now.artist == page[3]
		elseif artist then d.now.artist == title else false)
	local size = if width < 550 then 96 else 142
	local meta = `{d.count} songs  •  {d.duration // 60}m {math.floor(d.duration) % 60}s`
	return ui.row {
		align = "end", shrink = false,
		style = { padding = { if artist then 98 else 24, 24, 22, 24 }, gap = 18, gradient = if artist then `170deg, {d.accent}40, card` else nil },
		artist and song.cover and ui.column {
			area = { left = 0, top = 0, width = 1, height = 1 }, style = { clip = true },
			ui.image { src = song.cover, width = width, height = 262, fit = "cover" },
			ui.column { float = { at = "fill" }, style = { gradient = "180deg, card/45, card" } },
		},
		cover { side = size, song = song, round = artist },
		ui.column {
			grow = true, style = { gap = 9 },
			ui.text { kind, class = "music-caption" },
			ui.text { title, style = { font_size = if width > 600 then 32 else 23 }, weight = "bold", truncate = true },
			ui.row {
				align = "center",
				kind == "Album" and ui.row { class = "music-tap", msg = if d.remote then nil else { go = { "Artist", page[3] } }, ui.text { page[3] .. "  •", class = "music-quiet", truncate = true } },
				ui.text { meta, class = "music-quiet", truncate = true },
			},
			ui.row {
				align = "center",
				d.count > 0 and ui.row {
					class = "music-action", align = "center",
					msg = if active then { toggle = true } else { play = true },
					ui.icon { name = if active and d.playing then "pause" else "play" },
					ui.text { if active and d.playing then "Pause" else "Play" },
				},
				d.count > 0 and button { icon = "shuffle", tooltip = "Shuffle play", variant = "outline", msg = { play = true, shuffle = true } },
				not d.remote and button { icon = "pin", tooltip = if d.pinned then "Unpin" else "Pin to library", active = d.pinned, variant = "outline", msg = { pin = true } },
			},
		},
	}
end

local function picker(d: any)
	local services: { any } = {}
	for _, service in d.services do
		table.insert(services, ui.row {
			class = "music-nav", selected = service == d.service, shrink = false, align = "center",
			msg = if service == d.service then nil else { service = service },
			ui.text { service, weight = "medium", style = { font_size = 12 } },
		})
	end
	return ui.row { height = 42, align = "center", scroll = "x", shrink = false, style = { padding = { 0, 8 }, gap = 3 }, table.unpack(services) }
end

local function collection(d: any, state: any, width: number, compact: boolean)
	if d.catalogue then
		return ui.column {
			grow = true, gap = "none",
			compact and picker(d),
			service_player { data = d, width = width, query = state.query, login = state.spotify, seek = state.seek },
		}
	end
	local kind = d.page[1]
	local rows: { any } = {}
	local function heading(title: string)
		table.insert(rows, ui.row { class = "music-tools", shrink = false, ui.text { title, class = "music-heading" } })
	end
	if kind == "Album" or kind == "Artist" or kind == "Playlist" then
		table.insert(rows, hero(d, width))
		if kind == "Artist" then heading("Popular") end
	else
		heading(d.service or kind)
	end
	if d.remote then
		if compact then table.insert(rows, picker(d)) end
		if d.service == "Direct URL" then
			table.insert(rows, ui.column {
				class = "music-tools", shrink = false,
				ui.text { "Paste a direct audio or HLS URL. The address stays in this session.", class = "music-quiet" },
				ui.input { id = "audio-url", secret = true, change = "secret", placeholder = "https://…", submit = "direct" },
				ui.row { ui.button { "Play stream", msg = "direct", variant = "primary" } },
			})
		elseif d.service ~= "Internet Radio" and not d.connected then
			table.insert(rows, ui.column {
				class = "music-tools", shrink = false, max_width = 490,
				ui.text { if d.service == "Subsonic" then "Subsonic or Navidrome" else "Jellyfin", weight = "semibold", style = { font_size = 19 } },
				ui.input { id = "address", value = state.address, placeholder = "https://music.example.org", change = "address" },
				ui.input { id = "username", value = state.username, placeholder = "Username", change = "username" },
				ui.input { id = "password-" .. d.service, secret = true, placeholder = "Password", change = "secret", submit = "login" },
				ui.text { if string.sub(string.lower(state.address), 1, 7) == "http://" then "HTTP sends sign-in data and audio without encryption." else "Sign in for this session. Use HTTPS outside your trusted network.", class = "music-quiet" },
				ui.row { ui.button { if d.busy then "Connecting…" else "Sign in", msg = "login", variant = "primary", disabled = d.busy } },
			})
		end
	end
	if kind == "Search" or (d.remote and (d.service == "Internet Radio" or d.connected)) or kind == "Playlists" then
		local create = kind == "Playlists"
		local submit = if create then "create" elseif d.remote then "stream" else "find"
		table.insert(rows, ui.row {
			class = "music-tools", align = "center", shrink = false,
			ui.column { grow = true, ui.input {
				id = kind, value = if create then state.name else state.query, focus = true,
				placeholder = if create then "Playlist name" elseif d.service == "Internet Radio" then "Find a station or genre" else "Search songs, albums and artists",
				change = if create then "name" else "query", submit = submit,
			} },
			ui.button { if create then "Create playlist" else "Search", msg = submit },
		})
	end
	if d.service == "Jellyfin" and d.connected then
		local sections: { any } = {}
		for _, name in { "Songs", "Albums", "Artists", "Playlists", "Favorites" } do
			table.insert(sections, ui.button {
				name, small = true, variant = if d.section == name then "primary" else "ghost",
				msg = { browse = 0, section = name },
			})
		end
		table.insert(rows, ui.row { class = "music-tools", wrap = true, shrink = false, table.unpack(sections) })
		if d.collection and #d.rows > 0 then table.insert(rows, hero(d, width)) end
		local size = d.page_size
		local last = d.start + #d.rows + #d.cards
		if d.busy or d.total > size then
			table.insert(rows, ui.row {
				class = "music-tools", align = "center", shrink = false,
				d.busy and ui.text { "Loading…", class = "music-quiet" },
				ui.spacer(),
				d.total > size and ui.text { `{d.start + 1}–{last} of {d.total}`, class = "music-quiet" },
				d.total > size and button { icon = "chevron-left", tooltip = "Previous", disabled = d.start == 0, msg = { browse = math.max(0, d.start - size) } },
				d.total > size and button { icon = "chevron-right", tooltip = "Next", disabled = last >= d.total, msg = { browse = d.start + size } },
			})
		end
	elseif d.remote and d.service == "Internet Radio" then
		table.insert(rows, ui.row { class = "music-tools", ui.text { "SomaFM  ·  Live radio", class = "music-caption" } })
	elseif d.service == "Audius" then
		table.insert(rows, ui.row { class = "music-tools", ui.text {
			if d.busy then "Loading Audius…" elseif state.query == "" then "Trending on Audius" else "Tracks on Audius",
			class = "music-caption",
		} })
	elseif d.busy and d.connected then
		table.insert(rows, ui.row { class = "music-tools", ui.text { "Searching…", class = "music-quiet" } })
	end
	if kind == "Home" then heading("Albums") end
	local columns = math.min(math.max(1, #(d.cards or {})), math.max(1, math.floor((width - 20) / 164)))
	local side = math.min(212, math.floor((width - 40 - (columns - 1) * 16) / columns))
	local cards: { any } = {}
	for i, card in d.cards or {} do
		table.insert(cards, ui.column {
			width = side, class = "music-tap", msg = if d.remote then { browse = 0, collection = card.id } else { go = card.page },
			cover { song = card, side = side, round = card.page[1] == "Artist" },
			ui.text { card.title, weight = "semibold", truncate = true },
			ui.text { card.artist, class = "music-quiet", truncate = true },
		})
		if i % columns == 0 or i == #d.cards then
			table.insert(rows, ui.row { shrink = false, style = { padding = { 12, 18 }, gap = 16 }, table.unpack(cards) })
			cards = {}
		end
	end
	if kind == "Home" then heading(if d.recent then "Recently played" else "Songs") end
	if #d.rows > 0 then
		table.insert(rows, tracks { data = d, width = width, menu = state.menu })
	elseif not d.busy and #(d.cards or {}) == 0 and (not d.remote or d.connected or d.service == "Internet Radio") then
		table.insert(rows, ui.row {
			class = "music-tools", ui.text { if kind == "Playlist" then "Open a song’s ••• menu to add it here."
				elseif kind == "Playlists" then "Create a playlist, then add tracks from the song menu."
				elseif d.remote then "No matches. Try another search."
				elseif kind == "Liked Songs" then "Click a song’s heart to save it here."
				else "No songs here yet.", class = "music-quiet" },
		})
	end
	if d.service ~= "Jellyfin" and (d.count or 0) > 60 then
		table.insert(rows, ui.row {
			class = "music-tools", align = "center", justify = "center",
			button { icon = "chevron-left", tooltip = "Previous page", disabled = d.offset == 0, msg = { offset = d.offset - 60 } },
			ui.text { `{d.offset + 1}–{math.min(d.count, d.offset + 60)} of {d.count}` },
			button { icon = "chevron-right", tooltip = "Next page", disabled = d.offset + 60 >= d.count, msg = { offset = d.offset + 60 } },
		})
	end
	return ui.column { grow = true, class = "music-sheet", scroll = true, gap = "none", scroll_to = { y = 0, seq = table.concat(d.collection or d.page, "/") .. (d.service or "") .. (d.section or "") .. tostring(d.start or d.offset or 0) }, table.unpack(rows) }
end

local function verse(d: any, large: boolean)
	return lyrics {
		seekable = not (d.heos and d.heos.player), lines = d.lines or {}, time = d.position or 0, large = large,
		empty = if d.now.demo ~= nil then "Instrumental" elseif d.lyrics_state == "loading" then "Loading lyrics…" else nil,
	}
end

local function panel(d: any, name: string)
	local rows: { any } = {}
	local function item(song: any, index: number?)
		local edit = index and index > 0
		table.insert(rows, ui.row {
			align = "center", class = "music-tap", height = 50, shrink = false,
			msg = if not index then { toggle = true } else { jump = index },
			cover { song = song, side = 36 },
			details(song, index == nil),
			edit and index and index > 1 and button { icon = "chevron-up", tooltip = "Move up", size = "small", msg = { move = index, uid = song.uid, delta = -1 } },
			edit and button { icon = "x", tooltip = "Remove", size = "small", msg = { remove = index, uid = song.uid } },
		})
	end
	local function label(title: string)
		table.insert(rows, ui.row { shrink = false, style = { padding = { 18, 0, 8, 0 } }, ui.text { title, truncate = true, class = "music-caption" } })
	end
	if name == "Queue" then
		for i, song in d.history or {} do item(song, i - #d.history - 1) end
		if d.now.title then
			label("Now playing  ·  " .. d.now.album)
			item(d.now, nil)
		end
		label("Up next")
		for i, song in d.queue do item(song, i) end
	end
	return ui.column {
		width = 264, class = "music-rail", shrink = false,
		ui.row {
			align = "center", shrink = false, height = 32,
			ui.text { name, class = "music-caption" }, ui.spacer(),
			name == "Queue" and ui.row { class = "music-tap", msg = { reset = true }, ui.text { "Reset", class = "music-quiet" } },
			name == "Queue" and ui.row { class = "music-tap", msg = { clear = true }, ui.text { "Clear", class = "music-quiet" } },
			button { icon = "x", tooltip = "Close", size = "small", msg = "close" },
		},
		if name == "Lyrics" then verse(d, false) else ui.column { scroll = true, grow = true, gap = "none", table.unpack(rows) },
	}
end

local function expanded(d: any, width: number, height: number)
	local side = math.max(100, math.floor(math.min(width * 0.36, height - 250, 510)))
	return ui.row {
		grow = true, style = { gradient = `130deg, {d.now.accent or d.accent}38, background`, padding = { 16, 40 }, gap = 32 },
		ui.column {
			width = math.floor(width * 0.46), align = "center", justify = "center", style = { gap = 16 },
			ui.row { msg = "expand", cover { song = d.now, side = side } },
			ui.text { d.now.title or "Nothing playing", class = "music-heading", truncate = true },
			ui.text { d.now.artist or "", style = { font_size = 16, color = "muted-foreground" } },
		},
		verse(d, true),
	}
end

local function send(message: any)
	return { { to = "provider:music", msg = message } }
end

type State = {
	side: boolean, outputs: boolean?, heos: boolean?, host: string?, panel: string?, expanded: boolean, menu: string?, seek: number?,
	spotify: boolean?, query: string, name: string, address: string, username: string,
}

return mod<<State>> {
	region = "main",
	keys = { escape = "escape" },
	init = function(previous)
		local state: State = previous or { side = true, panel = "Queue", expanded = false, query = "", name = "", address = "", username = "" }
		state.seek, state.menu, state.outputs = nil, nil, false
		state.heos, state.host = false, ""
		state.address, state.username = "", ""
		return state
	end,
	update = function(state, msg)
		if typeof(msg) == "table" and (msg.msg == "find" or msg.msg == "create" or msg.msg == "stream" or msg.msg == "direct" or msg.msg == "login" or msg.msg == "heos-find") then
			msg = msg.msg
		end
		if msg == "spotify-account" then
			state.spotify = not state.spotify
		elseif msg == "open" or msg == "folder" then
			return state, { { to = "app:pick", msg = {
				kind = if msg == "folder" then "folder" else "open", prompt = "Import", multiple = true, reply = { picked = true },
			} } }
		elseif msg == "heos-panel" then
			state.heos, state.outputs = not state.heos, false
		elseif msg == "heos-find" then
			return state, send({ heos = { find = state.host or "" } })
		elseif msg == "escape" and state.heos then
			state.heos = false
		elseif msg == "outputs" then
			state.outputs, state.heos = not state.outputs, false
			if state.outputs then return state, send({ output = { refresh = true } }) end
		elseif msg == "escape" and state.outputs then
			state.outputs = false
		elseif msg == "side" then
			state.side = not state.side
		elseif msg == "library" then
			state.panel = nil
			state.side = true
		elseif msg == "search" then
			state.expanded = false
			return state, send({ go = { "Search", state.query } })
		elseif msg == "expand" then
			state.expanded = not state.expanded
		elseif msg == "escape" and state.expanded then
			state.expanded = false
		elseif msg == "escape" and state.menu then
			state.menu = nil
		elseif msg == "Queue" or msg == "Lyrics" then
			state.panel = if state.panel == msg and not state.expanded then nil else msg
			state.expanded = false
		elseif msg == "close" or msg == "escape" then
			state.panel = nil
		elseif msg == "create" then
			local name = state.name
			state.name = ""
			return state, send({ create = name })
		elseif msg == "direct" then
			return state, send({ direct = true })
		elseif msg == "login" then
			return state, send({ login = true, address = state.address, username = state.username })
		elseif msg == "stream" then
			return state, send({ query = state.query })
		elseif msg == "find" then
			return state, send({ go = { "Search", state.query } })
		elseif typeof(msg) == "table" then
			if msg.msg == "heos-host" then
				state.host = msg.value
			elseif msg.picked then
				if msg.paths and #msg.paths > 0 then
					state.expanded = false
					return state, send({ scan = msg.paths })
				end
			elseif msg.msg == "secret" then
				return state, send({ secret = msg.value })
			elseif msg.msg == "address" then
				state.address = msg.value
			elseif msg.msg == "username" then
				state.username = msg.value
			elseif msg.menu then
				state.menu = if state.menu == msg.menu then nil else msg.menu
			elseif msg.msg == "query" or msg.msg == "name" then
				if msg.msg == "query" then state.query = msg.value else state.name = msg.value end
			elseif msg.scrub then
				state.seek = if msg.phase == "up" then nil else msg.value
				if msg.phase == "up" then return state, send({ seek = msg.value }) end
			elseif msg.loudness then
				return state, send({ volume = msg.value, dragging = msg.phase ~= "up" })
			else
				state.menu = nil
				if msg.service or msg["local"] then state.spotify = false end
				if msg.go then state.expanded = false end
				if msg.service or msg.connect or msg["local"] or msg.section or msg.collection or msg.shelf or msg.logout then
					state.query, state.expanded = "", false
				end
				return state, send(msg)
			end
		end
	end,
	view = function(state, app)
		local d: any = (app :: any).music
		if not d or not d.page then
			return ui.column { grow = true, drag = true, align = "center", justify = "center", ui.text { "Opening music library…" } }
		end
		local routes: any = d.outputs or {}
		local current = routes.current
		local receiver = d.heos and d.heos.player
		local width, height = app.window.width or 1330, app.window.height or 820
		local right = not d.catalogue and state.panel ~= nil and width >= 740
		local left = state.side and width >= (if right then 965 elseif d.catalogue then 832 else 620)
		local center = math.max(300, width - (if left then 208 else 0) - (if right then 264 else 0))
		return ui.column {
			grow = true, gap = "none", drop = if d.remote then nil else { picked = true },
			ui.row {
				height = 40, align = "center", drag = true, shrink = false, style = { padding = { 0, 12, 0, 82 }, gap = 3 },
				not state.expanded and button { icon = "panel-left", msg = if width < 965 and right then "library" else "side", tooltip = "Library" },
				not state.expanded and not d.remote and button { icon = "chevron-left", msg = { go = "back" }, tooltip = "Back", disabled = not d.back },
				not state.expanded and not d.remote and button { icon = "chevron-right", msg = { go = "forward" }, tooltip = "Forward", disabled = not d.forward },
				ui.spacer(),
				(d.pending or 0) > 0 and ui.text { `Importing · {d.pending} remaining`, truncate = true, class = "music-quiet" },
				ui.row {
					align = "center", class = "music-nav", selected = state.heos or receiver ~= nil, msg = "heos-panel",
					tooltip = if receiver then "HEOS · " .. receiver.name else "Connect to HEOS",
					ui.icon { name = "cast", size = "small" },
					width > 610 and ui.text { if receiver and width > 780 then "HEOS · " .. receiver.name else "HEOS", class = "music-caption" },
				},
				not receiver and current and current.airplay and width > 720 and ui.text { current.name, truncate = true, class = "music-caption" },
				not receiver and ui.row {
					align = "center", class = "music-nav", selected = state.outputs, msg = "outputs",
					tooltip = if current then "Audio output · " .. current.name else "Audio output",
					ui.icon { name = "airplay", size = "small" },
					width > 610 and ui.text { "AirPlay", class = "music-caption" },
				},
				not d.remote and button { icon = "file-plus", msg = "open", tooltip = "Import files" },
				not d.remote and button { icon = "search", msg = "search", tooltip = "Search" },
				button { icon = if d.remote then "hard-drive" else "circle-user", msg = if d.remote then { ["local"] = true } else { connect = true }, tooltip = if d.remote then "Local library" else "Streaming" },
				not d.catalogue and button { icon = if state.expanded then "minimize" else "panel-right", msg = if state.expanded then "expand" elseif right then "close" else "Queue", tooltip = "Toggle panel" },
				button { icon = "palette", tooltip = "Themes", command = "show-themes" },
				ui.mount "feedback",
			},
			state.heos and d.heos and heos_panel {
				info = d.heos, host = state.host or "",
				buffering = d.buffering == true,
			},
			state.outputs and not receiver and audio_output {
				devices = routes.devices or {}, current = current, pending = routes.pending,
				error = routes.error, ready = routes.devices ~= nil,
			},
			d.error ~= "" and ui.row { class = "music-tools", shrink = false, ui.text { d.error, style = { color = "danger" } }, ui.spacer(), button { icon = "x", msg = { dismiss = true }, tooltip = "Dismiss" } },
			if state.expanded and not d.catalogue then expanded(d, width, height) else ui.row {
				grow = true, gap = "none",
				left and sidebar(d),
				collection(d, state, center, not left),
				right and panel(d, state.panel or "Queue"),
			},
			not d.catalogue and transport { data = d, width = width, panel = if right then state.panel else nil, expanded = state.expanded, seek = state.seek },
		}
	end,
}
