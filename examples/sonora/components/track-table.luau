local button = use "icon-button"
local cover = use "record-cover"

type Props = { data: any, width: number, menu: string? }

local function clock(seconds: number)
	return string.format("%d:%02d", seconds // 60, math.floor(seconds) % 60)
end

local function tools(d: any, song: any)
	local actions: { any } = {
		ui.button { "Play next", msg = { add = song.id, next = true }, small = true },
		ui.button { "Add to queue", msg = { add = song.id }, small = true },
	}
	if not d.remote then
		table.insert(actions, ui.button { "Album", small = true, msg = { go = { "Album", song.album, song.artist } } })
		table.insert(actions, ui.button { "Artist", small = true, msg = { go = { "Artist", song.artist } } })
		for _, name in d.lists or {} do
			local included = table.find(song.lists or {}, name)
			table.insert(actions, ui.button { (if included then "− " else "+ ") .. name, small = true, msg = { list = name, id = song.id } })
		end
	end
	return ui.row { scroll = "x", shrink = false, height = 44, align = "center", style = { padding = { 0, 12 } }, table.unpack(actions) }
end

return component {
	title = "Track table",
	category = "Content",
	icon = "list-music",
	description = "Numbered, sortable music rows with track actions and a playing indicator.",
	when = "Display songs on an album, in a playlist or among search results.",
	props = { data = "Collection and playback snapshot", width = "Available width", menu = "Track with actions open" },
	example = { data = { page = { "Songs" }, now = {}, rows = {} }, width = 640 },
	build = function(p: Props)
		local d = p.data
		local album = (d.collection or d.page)[1] == "Album"
		local wide = p.width > 620
		local function header(label: string, key: string, width: number?)
			return ui.row {
				width = width, grow = not width, align = "center", class = "music-tap",
				msg = if d.remote then nil else { sort = key },
				ui.text { label, class = "music-quiet" },
				not d.remote and ui.icon { name = if d.sort == key then (if d.reverse then "arrow-up" else "arrow-down") else "chevrons-up-down", size = "small" },
			}
		end
		local rows: { any } = {
			ui.row {
				height = 34, class = "music-track", align = "center", shrink = false, style = { background = "#ffffff06", color = "muted-foreground" },
				ui.row { width = 22, ui.text { "#" } },
				header("Title", "title", nil),
				wide and not album and header("Album", "album", math.floor(p.width * 0.22)),
				wide and not d.remote and header("Plays", "plays", 88),
				header("Length", "duration", 72),
				ui.row { width = 26 },
			},
		}
		for i, song in d.rows do
			local active = d.now.id == song.id
			local showArtist = not album or song.artist ~= (d.collection or d.page)[3]
			local play = if active then { toggle = true } else { play = song.id }
			table.insert(rows, ui.row {
				class = "music-track", height = 52, shrink = false, align = "center", msg = play, context = { menu = song.id },
				style = { background = if active then d.accent .. "24" else nil },
				ui.row {
					width = 22, style = { color = if active then d.accent else "muted-foreground" },
					if active then ui.icon { name = if d.playing then "audio-lines" else "music-2" } else ui.text { tostring((d.start or d.offset or 0) + i) },
				},
				ui.row {
					grow = true, align = "center",
					not album and cover { side = 36, song = song },
					ui.column {
						grow = true, gap = "none",
						ui.text { song.title, weight = "medium", truncate = true },
						showArtist and ui.text { song.artist, truncate = true, class = "music-quiet" },
					},
					(not d.remote or d.service == "Jellyfin") and button { icon = "heart", active = song.liked, size = "small", tooltip = "Like song", msg = { like = song.id } },
				},
				wide and not album and ui.row {
					width = math.floor(p.width * 0.22), msg = if not d.remote then { go = { "Album", song.album, song.artist } } else nil,
					ui.text { song.album, truncate = true, class = "music-quiet" },
				},
				wide and not d.remote and ui.row { width = 88, ui.text { tostring(song.plays or 0), class = "music-quiet" } },
				ui.row { width = 72, ui.text { if song.duration > 0 then clock(song.duration) elseif d.remote then "Live" else "", class = "music-quiet" } },
				button { icon = "ellipsis", tooltip = "Track actions", msg = { menu = song.id }, size = "small" },
			})
			if p.menu == song.id then table.insert(rows, tools(d, song)) end
		end
		return ui.column { shrink = false, gap = "none", table.unpack(rows) }
	end,
}
