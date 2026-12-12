return mod {
	window = { titlebar = "hidden", traffic_lights = { x = 14, y = 15 }, size = { width = 1330, height = 820 } },
	menus = {
		{ title = "Music", items = {
			{ label = "Import Files…", to = "player", msg = "open", shortcut = "secondary-o" },
			{ label = "Import Folder…", to = "player", msg = "folder", shortcut = "secondary-shift-o" },
			{ label = "Search", to = "player", msg = "search", shortcut = "secondary-f" },
			{ label = "HEOS Receiver…", to = "player", msg = "heos-panel" },
			{ label = "AirPlay and Audio Output…", to = "player", msg = "outputs" },
			{ label = "Play or Pause", to = "player", msg = { toggle = true }, shortcut = "secondary-p" },
			{ label = "Next", to = "player", msg = { next = true }, shortcut = "secondary-right" },
			{ label = "Previous", to = "player", msg = { prev = true }, shortcut = "secondary-left" },
		} },
		{ title = "View", items = {
			{ label = "Queue", to = "player", msg = "Queue", shortcut = "secondary-j" },
			{ label = "Lyrics", to = "player", msg = "Lyrics", shortcut = "secondary-l" },
			{ label = "Now Playing", to = "player", msg = "expand", shortcut = "secondary-shift-f" },
		} },
	},
	view = function()
		return ui.column { grow = true, gap = "none", ui.region "main" }
	end,
}
