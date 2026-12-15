-- Finder's shell: hidden title bar with traffic lights, view switcher
-- (Icons / List / Columns / Gallery), sidebar + main file browser +
-- toggleable preview inspector, and a bottom path + status bar.

local icon_button = use "icon-button"
local segmented = use "segmented"
local title_bar = use "title-bar"
local search = use "search-field"

local function loose(list: { any }): { any }
	return list
end

local MENUS: { { title: string, items: { any } } } = {
	{ title = "File", items = {
		{ label = "New Folder…", msg = "new-folder-open", to = "browser", shortcut = "secondary-shift-n" },
		"-",
		{ label = "Open", msg = "open-selected", to = "browser", shortcut = "secondary-down" },
		{ label = "Quick Look", msg = "quicklook-toggle", to = "browser", shortcut = "secondary-y" },
		"-",
		{ label = "Rename…", msg = "rename-open", to = "browser" },
		{ label = "Duplicate", msg = "duplicate-selected", to = "browser", shortcut = "secondary-d" },
		{ label = "Move to Trash", msg = "trash-selected", to = "browser", shortcut = "secondary-backspace" },
		"-",
		{ label = "Refresh", msg = "refresh", to = "browser", shortcut = "secondary-r" },
	} },
	{ title = "Edit", items = {
		{ label = "Copy Item", msg = "copy-selected", to = "browser", shortcut = "secondary-c" },
		{ label = "Paste Item", msg = "paste-here", to = "browser", shortcut = "secondary-v" },
		{ label = "Move Item Here", msg = "move-here", to = "browser", shortcut = "secondary-alt-v" },
	} },
	{ title = "View", items = {
		{ label = "as Icons", msg = { mode = "icons" }, shortcut = "secondary-1", checked = { mode = "icons" } },
		{ label = "as List", msg = { mode = "list" }, shortcut = "secondary-2", checked = { mode = "list" } },
		{ label = "as Columns", msg = { mode = "columns" }, shortcut = "secondary-3", checked = { mode = "columns" } },
		{ label = "as Gallery", msg = { mode = "gallery" }, shortcut = "secondary-4", checked = { mode = "gallery" } },
		"-",
		{ label = "Show or Hide Sidebar", msg = "toggle-sidebar", shortcut = "secondary-alt-s" },
		{ label = "Show or Hide Preview", msg = "toggle-inspector", shortcut = "secondary-shift-p" },
		"-",
		{ label = "Show or Hide Hidden Files", msg = "toggle-hidden", to = "browser", shortcut = "secondary-shift-." },
		"-",
		{ label = "Sort by Name", msg = { sort = "name" }, to = "browser" },
		{ label = "Sort by Date Modified", msg = { sort = "modified" }, to = "browser" },
		{ label = "Sort by Size", msg = { sort = "size" }, to = "browser" },
		{ label = "Sort by Kind", msg = { sort = "kind" }, to = "browser" },
	} },
	{ title = "Go", items = {
		{ label = "Back", msg = "back", to = "browser", shortcut = "secondary-[" },
		{ label = "Forward", msg = "forward", to = "browser", shortcut = "secondary-]" },
		{ label = "Enclosing Folder", msg = "up", to = "browser", shortcut = "secondary-up" },
		"-",
		{ label = "Go to Folder…", msg = "goto-open", to = "browser", shortcut = "secondary-shift-g" },
		"-",
		{ label = "Home", msg = { go = "~" }, to = "browser", shortcut = "secondary-shift-h" },
		{ label = "Desktop", msg = { go = "~/Desktop" }, to = "browser", shortcut = "secondary-shift-d" },
		{ label = "Documents", msg = { go = "~/Documents" }, to = "browser", shortcut = "secondary-shift-o" },
		{ label = "Downloads", msg = { go = "~/Downloads" }, to = "browser", shortcut = "secondary-alt-l" },
	} },
	{ title = "Window", items = {
		{ label = "Minimize", command = "minimize", shortcut = "secondary-m" },
		{ label = "Zoom", command = "maximize" },
	} },
}

type State = {
	mode: string,
	sidebar: boolean,
	inspector: boolean,
	query: string,
}

local function folder_title(path: string?): string
	if not path or path == "" then
		return "Finder"
	end
	if path == "/" then
		return "Macintosh HD"
	end
	return string.match(path, "([^/\\]+)[/\\]*$") or path
end

return mod {
	window = {
		titlebar = "hidden",
		traffic_lights = { x = 18, y = 14 },
		size = { width = 1360, height = 840 },
	},

	about = {
		version = "0.2",
		description = "A macOS Finder-style local file explorer on Moonframe.",
		website = "https://github.com/moonframehq/moonframe",
		copyright = "MIT licensed",
	},

	menus = MENUS,

	init = function(previous: State?): State
		return {
			mode = if previous and previous.mode then previous.mode else "list",
			sidebar = if previous and previous.sidebar ~= nil then previous.sidebar else true,
			inspector = if previous and previous.inspector ~= nil then previous.inspector else true,
			query = "",
		}
	end,

	update = function(state: State, msg: any)
		if msg == "toggle-sidebar" then
			state.sidebar = not state.sidebar
			return state
		elseif msg == "toggle-inspector" then
			state.inspector = not state.inspector
			return state
		elseif type(msg) == "table" and msg.mode then
			local next_mode = tostring(msg.mode)
			if next_mode == "icons" or next_mode == "list" or next_mode == "columns" or next_mode == "gallery" then
				state.mode = next_mode
				return state, { { to = "browser", msg = { mode = next_mode } } }
			end
		elseif type(msg) == "table" and msg.query ~= nil then
			state.query = tostring(msg.query)
			return state, { { to = "browser", msg = { filter = state.query } } }
		elseif msg == "clear-search" then
			state.query = ""
			return state, { { to = "browser", msg = { filter = "" } } }
		end
	end,

	view = function(state: State, app)
		local fs = app.fs
		local current = fs and fs.path or nil
		local show_hidden = fs and fs.show_hidden == true
		-- Miller Columns includes its own inline preview column.
		local show_inspector = state.inspector and state.mode ~= "columns"

		local bar = title_bar {
			window = app.window,
			title = folder_title(current),
			leading = {
				icon_button {
					icon = if state.sidebar then "panel-left-close" else "panel-left-open",
					tooltip = "Show or Hide Sidebar",
					active = state.sidebar,
					msg = "toggle-sidebar",
				},
				icon_button {
					icon = "chevron-left",
					tooltip = "Back (⌘[)",
					msg = "back",
					to = "browser",
				},
				icon_button {
					icon = "chevron-right",
					tooltip = "Forward (⌘])",
					msg = "forward",
					to = "browser",
				},
				icon_button {
					icon = "arrow-up",
					tooltip = "Enclosing Folder (⌘↑)",
					msg = "up",
					to = "browser",
				},
			},
			actions = {
				segmented {
					small = true,
					selected = state.mode,
					event = "mode",
					options = loose {
						{ id = "icons", label = "Icons", icon = "layout-grid" },
						{ id = "list", label = "List", icon = "list" },
						{ id = "columns", label = "Columns", icon = "columns-3" },
						{ id = "gallery", label = "Gallery", icon = "gallery-horizontal" },
					},
				},
				icon_button {
					icon = "folder-plus",
					tooltip = "New Folder (⇧⌘N)",
					msg = "new-folder-open",
					to = "browser",
				},
				icon_button {
					icon = if show_hidden then "eye" else "eye-off",
					tooltip = if show_hidden then "Hide Hidden Files (⇧⌘.)" else "Show Hidden Files (⇧⌘.)",
					active = show_hidden,
					msg = "toggle-hidden",
					to = "browser",
				},
				icon_button {
					icon = "panel-right",
					tooltip = "Show or Hide Preview (⇧⌘P)",
					active = show_inspector,
					msg = "toggle-inspector",
				},
				search {
					id = "finder-filter",
					value = state.query,
					placeholder = "Filter folder",
					icon = true,
					width = 190,
					change = { query = "" },
					cancel = "clear-search",
				},
			},
		}

		local body = ui.hsplit {
			id = "finder-split",
			ui.pane {
				size = 216,
				min = 170,
				max = 320,
				fixed = true,
				visible = state.sidebar,
				surface = "sidebar",
				ui.mount "sidebar",
			},
			ui.pane {
				min = 420,
				ui.mount "browser",
			},
			ui.pane {
				size = 280,
				min = 220,
				max = 420,
				fixed = true,
				visible = show_inspector,
				surface = "sidebar",
				ui.mount "inspector",
			},
		}

		return ui.column {
			grow = true,
			gap = "none",
			bar,
			ui.divider(),
			body,
			ui.mount "statusbar",
			ui.row {
				float = { at = "bottom-right", inset = 20 },
				ui.mount "feedback",
			},
		}
	end,
}
