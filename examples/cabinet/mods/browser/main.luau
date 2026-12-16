-- Main file browser: List, Icons, Miller Columns, and Gallery views,
-- navigation history, live filename filter, keyboard nav, and Quick Look.

local cabinet_error = use "cabinet-error"
local cabinet_list = use "cabinet-list"
local cabinet_icons = use "cabinet-icons"
local cabinet_columns = use "cabinet-columns"
local cabinet_gallery = use "cabinet-gallery"
local cabinet_quicklook = use "cabinet-quicklook"
local cabinet_modal = use "cabinet-modal"
local cabinet_shelf = use "cabinet-shelf"

type Visit = { path: string, selected: string?, id: string?, index: number? }

type State = {
	mode: string,
	tile_size: number,
	quicklook: boolean,
	modal: string?,
	modal_value: string,
	modal_target: string?,
	modal_target_name: string?,
	clipboard: { string },
	system_clipboard: boolean,
	current: string,
	home: string,
	history: { Visit },
	restore: Visit?,
	history_idx: number,
	selected: string?,
	selected_entry: any,
	selection: { [string]: boolean }, -- path -> is directory, nil means unselected
	anchor: number?,
	shelf: { string },
	shelf_open: boolean,
	moving: string?,
	ticket: number,
	filter: string,
	sort: string,
	descending: boolean,
	show_hidden: boolean,
	listing: {},
	revision: number?,
	index: number?,
	reveal: number?,
	inspector: boolean,
	strip: number,
	viewport: any,
	preferred_col: number?,
	scrub: any,
	tool: string?,
	requested: string?,
	pending: boolean,
	pending_select: string?,
	pending_select_first: boolean?,
	context_path: string?,
}

-- Current folder's virtual list from `provider/fs`: kept outside persisted
-- `state` because `VirtualList` is a native userdata that cannot be serialized.
local entries: any = {}

local function parent_dir(path: string): string
	if path == "" or path == "/" then
		return "/"
	end
	local trimmed = string.gsub(path, "/+$", "")
	local parent = string.match(trimmed, "^(.*)/[^/]+$")
	if not parent or parent == "" then
		return "/"
	end
	return parent
end

-- Up to 4 ancestor directories leading down to `current`, for Miller columns.
-- Stops at `home` so opening your home folder starts cleanly in column 1.
local function ancestor_paths(current: string, home: string): { string }
	if current == "" or current == "/" or (home ~= "" and current == home) then
		return {}
	end
	local chain = {}
	local cursor = current
	for _ = 1, 4 do
		local p = parent_dir(cursor)
		if p == cursor then
			break
		end
		table.insert(chain, 1, p)
		if p == home or p == "/" then
			break
		end
		cursor = p
	end
	return chain
end

-- Request indices in this exact listing revision. Native code resolves paths;
-- a recycled row can never direct the decoder to a different file.
local function demand(state: State, sends: { any })
	if state.pending or not state.revision then return sends end
	local first, last, size = 1, 0, 96
	if state.mode == "icons" then
		local window = state.viewport
		if not window then return sends end
		first = (window.first - 1) * window.cols + 1
		last = (window.last + 1) * window.cols
		size = window.tile
	elseif state.mode == "gallery" then
		first, last = math.max(1, state.strip - 4), state.strip + 32
	else
		return sends
	end
	table.insert(sends, { to = "provider:fs", msg = { thumbs = {
		first = first, last = last, size = size, revision = state.revision,
	} } })
	return sends
end

local function tool_sends(state: State): { any }
	if state.tool == "assistant" then
		local paths = {}
		for path in state.selection do
			if #paths >= 100 then break end
			table.insert(paths, path)
		end
		return { { to = "assistant", msg = { selection = paths } } }
	elseif state.tool == "media" then
		local file = state.selected_entry
		return { { to = "media", msg = { view = "media", path = if file and not file.dir then file.path else "" } } }
	end
	return {}
end

-- Selection is local. Only a visible preview consumer needs filesystem work.
local function preview_sends(state: State, stepping: boolean?): { any }
	local col_dir = state.mode == "columns" and state.selected_entry ~= nil and state.selected_entry.dir == true
	local visible = state.inspector or state.quicklook or (state.mode == "columns" and not col_dir) or state.mode == "gallery"
	local path = if visible then state.selected else nil
	local sends = tool_sends(state)
	if path == state.requested then return sends end
	state.requested = path
	table.insert(sends, { to = "provider:fs", msg = { preview = path or false, stepping = stepping == true and not state.quicklook } })
	if state.inspector then
		table.insert(sends, { to = "inspector", msg = { expected = path or false } })
	end
	return sends
end

-- Never walk an entire virtual directory to count a selection.
local function selected_paths(state: State): { string }
	local out = {}
	for path in state.selection do
		table.insert(out, path)
	end
	if #out == 0 and state.selected then
		out = { state.selected }
	end
	return out
end

local function add_unique(list: { string }, paths: { string })
	local seen = {}
	for _, p in list do
		seen[p] = true
	end
	for _, p in paths do
		if not seen[p] then
			seen[p] = true
			table.insert(list, p)
		end
	end
end

local function remove_paths(list: { string }, gone: { string }): { string }
	local drop = {}
	for _, p in gone do
		drop[p] = true
	end
	local out = {}
	for _, p in list do
		if not drop[p] then
			table.insert(out, p)
		end
	end
	return out
end

local function clear_selection(state: State): { any }
	state.selection = {}
	state.anchor = nil
	state.selected = nil
	state.selected_entry = nil
	state.index = nil
	state.reveal = nil
	state.quicklook = false
	local sends = preview_sends(state)
	table.insert(sends, { to = "statusbar", msg = { selected = false } })
	return sends
end

local function watch_payload(state: State, path: string): { string }
	if state.mode == "columns" then
		local paths = ancestor_paths(path, state.home)
		if state.selected_entry and state.selected_entry.dir and state.selected and state.selected ~= path then
			table.insert(paths, state.selected)
		end
		return paths
	end
	return {}
end

local function navigate_to(state: State, path: string, position: number?)
	if path == "" then
		return {}
	end
	-- Reopening the current folder can legitimately publish no change.
	if path == state.current then
		return { { to = "provider:fs", msg = { refresh = true } } }
	end
	if state.history_idx > 0 then
		state.history[state.history_idx] = {
			path = state.current, index = state.index, selected = state.selected,
			id = if state.selected_entry then state.selected_entry.id else nil,
		}
	end
	state.restore = nil
	if position then
		state.history_idx = position
		state.restore = state.history[position]
	else
		while #state.history > state.history_idx do
			table.remove(state.history)
		end
		table.insert(state.history, { path = path })
		state.history_idx = #state.history
	end
	state.current = path
	state.context_path = nil
	entries = {}
	state.strip = 0
	state.pending = true
	local sends = clear_selection(state)
	table.insert(sends, { to = "provider:fs", msg = { open_dir = path, watch = watch_payload(state, path), preview = false } })
	return sends
end

local function status_send(state: State, entry: any): any
	local count = #selected_paths(state)
	return { to = "statusbar", msg = { selected = { size_label = entry.size_label, count = count } } }
end

-- `mode`: nil replaces the selection; "toggle" flips one item; "range"
-- selects from the anchor through `index`.
local function select_entry(state: State, index: number, reveal: boolean, mode: string?, stepping: boolean?): { any }
	local entry = entries[index]
	if not entry or state.pending then
		return {}
	end
	if mode == "toggle" then
		if state.selection[entry.path] ~= nil then
			state.selection[entry.path] = nil
			if next(state.selection) == nil then
				return clear_selection(state)
			end
			if state.selected == entry.path then
				-- Hand the primary item to the last remaining selected row.
				local rest = selected_paths(state)
				local last = rest[#rest]
				for i, e in entries do
					if e.path == last then
						index = i
						entry = e
					end
				end
			else
				local sends = preview_sends(state)
				table.insert(sends, status_send(state, state.selected_entry))
				return sends
			end
		else
			state.selection[entry.path] = entry.dir == true
			state.anchor = index
		end
	elseif mode == "range" then
		local from = state.anchor or state.index or index
		local lo, hi = math.min(from, index), math.max(from, index)
		state.selection = {}
		for i = lo, hi do
			local item = entries[i]
			state.selection[item.path] = item.dir == true
		end
		state.anchor = from
	else
		state.selection = { [entry.path] = entry.dir == true }
		state.anchor = index
	end
	state.restore = nil
	state.preferred_col = nil
	state.index = index
	state.reveal = if reveal then index else nil
	state.selected = entry.path
	state.selected_entry = entry
	local sends = preview_sends(state, stepping)
	if state.mode == "columns" then
		table.insert(sends, { to = "provider:fs", msg = { watch = watch_payload(state, state.current) } })
	end
	table.insert(sends, status_send(state, entry))
	return sends
end

return mod {
	subscribe = { "provider/fs" },

	keys = {
		["up"] = "move-up",
		["down"] = "move-down",
		["left"] = "step-prev",
		["right"] = "step-next",
		["secondary-y"] = "quicklook-toggle",
		["secondary-i"] = "ctx-get-info",
		["escape"] = "quicklook-close",
		["enter"] = "rename-open",
		["secondary-down"] = "open-selected",
		["secondary-o"] = "open-selected",
		["secondary-alt-a"] = "deselect-all",
		["secondary-up"] = "up",
		["secondary-["] = "back",
		["secondary-]"] = "forward",
		["secondary-shift-."] = "toggle-hidden",
		["secondary-shift-n"] = "new-folder-open",
		["secondary-shift-g"] = "goto-open",
		["secondary-d"] = "duplicate-selected",
		["secondary-backspace"] = "trash-selected",
		["secondary-c"] = "copy-selected",
		["secondary-alt-c"] = "copy-pathnames",
		["shift-up"] = "extend-up",
		["shift-down"] = "extend-down",
		["secondary-a"] = "select-all",
		["secondary-shift-e"] = "shelf-add",
		["secondary-shift-s"] = "shelf-toggle",
		["secondary-v"] = "paste-here",
		["secondary-alt-v"] = "move-here",
	},

	init = function(previous: State?): State
		return {
			mode = if previous and previous.mode then previous.mode else "list",
			tile_size = if previous and previous.tile_size then previous.tile_size else 128,
			quicklook = false,
			modal = nil,
			modal_value = "",
			modal_target = nil,
			modal_target_name = nil,
			clipboard = {},
			system_clipboard = false,
			ticket = if previous then previous.ticket or 0 else 0,
			current = "",
			home = "",
			history = {},
			history_idx = 0,
			selected = nil,
			selected_entry = nil,
			selection = {},
			anchor = nil,
			shelf = if previous and previous.shelf then previous.shelf else {},
			shelf_open = false,
			filter = "",
			sort = "name",
			descending = false,
			show_hidden = false,
			listing = {},
			inspector = previous ~= nil and previous.inspector == true,
			strip = 0,
			pending = false,
		}
	end,

	update = function(state: State, msg: any)
		if type(msg) == "table" and msg.topic == "provider/fs" then
			local fs = msg.value
			if not fs then
				return
			end
			if fs.home and fs.home ~= "" then
				state.home = fs.home
			end
			if fs.path and fs.path ~= "" then
				if state.current == "" then
					state.history = { { path = fs.path } }
					state.history_idx = 1
				end
				state.current = fs.path
			end
			state.sort = fs.sort or state.sort
			state.descending = fs.descending == true
			state.show_hidden = fs.show_hidden == true
			state.system_clipboard = fs.system_clipboard == true
			local dir = fs.directories and fs.directories[state.current]
			state.pending = not dir or dir.loading == true or (fs.filter or "") ~= state.filter
			entries = if not state.pending and dir then dir.entries or {} else {}
			-- Tiny identity token: memoized rows must not pin entire old listings.
			local revision = dir and dir.revision
			local changed = revision ~= state.revision
			if changed then
				state.listing = {}
				state.revision = revision
			end
			local receipt = fs.move_receipt
			if receipt and state.moving and receipt.ticket == state.ticket then
				if state.moving == "shelf" then
					state.shelf = remove_paths(state.shelf, receipt.completed)
				else
					state.clipboard = remove_paths(state.clipboard, receipt.completed)
				end
				state.moving = nil
			end
			local visit = state.restore
			if visit and visit.path == state.current and dir and not state.pending and not dir.partial then
				state.restore = nil
				local index = visit.index
				local row = if index then entries[index] else nil
				if index and row and row.path == visit.selected and row.id == visit.id and row.id ~= "0000000000000000" then
					return state, demand(state, select_entry(state, index, true))
				end
			end
			if not state.pending and state.pending_select then
				local target = state.pending_select
				state.pending_select = nil
				state.pending_select_first = nil
				for i, e in entries do
					if e.path == target then
						return state, demand(state, select_entry(state, i, true))
					end
				end
			elseif not state.pending and state.pending_select_first then
				state.pending_select_first = nil
				if #entries > 0 then
					return state, demand(state, select_entry(state, 1, true))
				end
			end
			if state.selected and state.index then
				local found = entries[state.index]
				-- Don't silently retain a replaced file or unverified secondary
				-- selection across revisions. Never scan the directory in Luau.
				if not found or found.path ~= state.selected or (state.selected_entry and found.id ~= state.selected_entry.id)
					or (changed and next(state.selection, (next(state.selection))) ~= nil) then
					return state, demand(state, clear_selection(state))
				end
				state.selected_entry = found
			elseif state.mode == "gallery" and not state.restore and #entries > 0 then
				return state, demand(state, select_entry(state, 1, true))
			end
			if changed then return state, demand(state, {}) end
			return state
		end

		if type(msg) == "string" then
			state.context_path = nil
		end
		if msg == "back" or msg == "forward" then
			local position = state.history_idx + (if msg == "back" then -1 else 1)
			local visit = state.history[position]
			if visit then return state, navigate_to(state, visit.path, position) end
			return
		elseif msg == "up" then
			local parent = parent_dir(state.current)
			if parent ~= state.current then
				return state, navigate_to(state, parent)
			end
			return
		elseif msg == "refresh" then
			return state, { { to = "provider:fs", msg = { refresh = true } } }
		elseif msg == "toggle-hidden" then
			state.show_hidden = not state.show_hidden
			return state, { { to = "provider:fs", msg = { show_hidden = state.show_hidden } } }
		elseif msg == "quicklook-close" then
			if state.modal then
				state.modal = nil
				return state
			end
			if state.quicklook then
				state.quicklook = false
				return state, preview_sends(state)
			end
			return
		elseif msg == "modal-close" then
			state.modal = nil
			return state
		elseif msg == "goto-open" then
			state.modal = "goto"
			state.modal_value = state.current
			state.modal_target = nil
			state.modal_target_name = nil
			return state
		elseif msg == "new-folder-open" then
			state.modal = "mkdir"
			state.modal_value = "Untitled Folder"
			state.modal_target = state.current
			state.modal_target_name = nil
			return state
		elseif msg == "rename-open" then
			local entry = state.selected_entry
			if not entry then
				return
			end
			state.modal = "rename"
			state.modal_value = entry.name
			state.modal_target = entry.path
			state.modal_target_name = entry.name
			return state
		elseif msg == "modal-submit" then
			local kind = state.modal
			local value = state.modal_value
			local target = state.modal_target
			state.modal = nil
			if kind == "goto" and value ~= "" then
				return state, navigate_to(state, value)
			elseif kind == "mkdir" then
				return state, { { to = "provider:fs", msg = { mkdir = { parent = state.current, name = value } } } }
			elseif kind == "rename" and target and value ~= "" then
				return state, { { to = "provider:fs", msg = { rename = { path = target, name = value } } } }
			end
			return state
		elseif msg == "duplicate-selected" then
			local sends = {}
			for _, path in selected_paths(state) do
				table.insert(sends, { to = "provider:fs", msg = { duplicate = path } })
			end
			if #sends > 0 then
				return state, sends
			end
			return
		elseif msg == "trash-selected" then
			local paths = selected_paths(state)
			if #paths > 0 then
				local sends = clear_selection(state)
				state.clipboard = remove_paths(state.clipboard, paths)
				state.shelf = remove_paths(state.shelf, paths)
				table.insert(sends, { to = "provider:fs", msg = { trash = paths } })
				return state, sends
			end
			return
		elseif msg == "copy-selected" or msg == "copy-pathnames" then
			if state.modal then return end
			local paths = selected_paths(state)
			if #paths == 0 then return end
			if state.system_clipboard then
				local action = if msg == "copy-selected" then "copy" else "pathnames"
				return state, { { to = "provider:fs", msg = { clipboard = { action = action, paths = paths } } } }
			end
			if msg == "copy-pathnames" then return end
			if state.moving == "clipboard" then state.moving = nil end
			state.clipboard = paths
			return state
		elseif state.system_clipboard and (msg == "paste-here" or msg == "move-here") then
			if state.modal or state.pending or state.current == "" then return end
			local action = if msg == "move-here" then "move" else "paste"
			return state, { { to = "provider:fs", msg = { clipboard = { action = action, destination = state.current } } } }
		elseif msg == "paste-here" then
			if not state.modal and #state.clipboard > 0 and state.current ~= "" then
				return state, { { to = "provider:fs", msg = { copy = { sources = state.clipboard, dest_dir = state.current } } } }
			end
			return
		elseif msg == "move-here" or msg == "shelf-move" then
			local sources = if msg == "move-here" then state.clipboard else state.shelf
			if state.modal or state.moving or #sources == 0 or state.current == "" then return end
			state.ticket += 1
			state.moving = if msg == "move-here" then "clipboard" else "shelf"
			return state, { { to = "provider:fs", msg = { move = { sources = sources, dest_dir = state.current, ticket = state.ticket } } } }
		elseif msg == "undo-files" or msg == "redo-files" then
			if state.modal then return end
			return state, { { to = "provider:fs", msg = { replay = msg == "redo-files" } } }
		elseif msg == "deselect-all" then
			return state, clear_selection(state)
		elseif msg == "select-all" then
			if state.pending or #entries == 0 then
				return
			end
			local sends = if state.selected then {} else select_entry(state, 1, true)
			for _, e in entries do
				state.selection[e.path] = e.dir == true
			end
			state.anchor = 1
			for _, send in tool_sends(state) do table.insert(sends, send) end
			table.insert(sends, status_send(state, state.selected_entry or entries[1]))
			return state, sends
		elseif msg == "extend-up" or msg == "extend-down" then
			if #entries == 0 then
				return
			end
			local idx = state.index
			local next_idx = if not idx then 1 elseif msg == "extend-down" then math.min(#entries, idx + 1) else math.max(1, idx - 1)
			return state, select_entry(state, next_idx, true, "range")
		elseif msg == "shelf-add" then
			local paths = selected_paths(state)
			if #paths == 0 then
				return
			end
			add_unique(state.shelf, paths)
			state.shelf_open = true
			return state
		elseif msg == "shelf-toggle" then
			state.shelf_open = not state.shelf_open
			return state
		elseif msg == "shelf-clear" then
			state.shelf = {}
			return state
		elseif msg == "shelf-copy" then
			if #state.shelf == 0 or state.current == "" then return end
			return state, { { to = "provider:fs", msg = { copy = { sources = state.shelf, dest_dir = state.current } } } }
		elseif msg == "quicklook-toggle" then
			if state.modal ~= nil then
				return
			end
			if state.quicklook then
				state.quicklook = false
				return state, preview_sends(state)
			end
			if #entries == 0 then
				return
			end
			state.quicklook = true
			state.requested = nil
			if state.index then return state, preview_sends(state) end
			return state, select_entry(state, 1, true)
		elseif msg == "ctx-close" then
			return state
		elseif msg == "ctx-get-info" then
			return state, { { to = "shell", msg = "open-inspector" } }
		elseif msg == "ctx-storage-map" then
			local target = if state.selected_entry and state.selected_entry.dir then state.selected else state.current
			return state, { { to = "shell", msg = { tool = "storage", path = target } } }
		elseif msg == "move-up" or msg == "move-down" or msg == "step-prev" or msg == "step-next" then
			if (msg == "step-prev" or msg == "step-next") and state.mode == "columns" and not state.quicklook then
				if msg == "step-next" and state.selected_entry and state.selected_entry.dir and state.selected then
					state.pending_select_first = true
					return state, navigate_to(state, state.selected)
				elseif msg == "step-prev" and state.current ~= "" and state.current ~= "/" and state.current ~= state.home then
					local prev_dir = state.current
					state.pending_select = prev_dir
					return state, navigate_to(state, parent_dir(prev_dir))
				end
				return
			end
			if (msg == "step-prev" or msg == "step-next") and not state.quicklook and state.mode ~= "gallery" and state.mode ~= "icons" then
				return
			end
			local visible = entries
			if #visible == 0 then
				return
			end
			local idx = state.index
			local forward = msg == "move-down" or msg == "step-next"
			local vertical = msg == "move-up" or msg == "move-down"
			local stepping = if state.mode == "gallery" then not vertical else vertical or state.mode == "icons"
			local next_idx = if not idx then 1 else math.clamp(idx + (if forward then 1 else -1), 1, #visible)
			local col = nil
			if idx and vertical and state.mode == "icons" and not state.quicklook and state.viewport then
				local cols = state.viewport.cols
				local row = math.floor((idx - 1) / cols) + (if forward then 1 else -1)
				if row < 0 or row * cols >= #visible then return end
				col = state.preferred_col or (idx - 1) % cols
				next_idx = math.min(#visible, row * cols + col + 1)
			end
			local sends = select_entry(state, next_idx, true, nil, stepping)
			state.preferred_col = col
			return state, sends
		elseif msg == "open-selected" then
			local entry = state.selected_entry
			if not entry then
				return
			end
			if entry.dir then
				return state, navigate_to(state, entry.path)
			end
			return state, { { to = "provider:fs", msg = { open = entry.path } } }
		elseif type(msg) == "table" then
			if msg.modal_value ~= nil then
				state.modal_value = tostring(msg.value or msg.modal_value)
				return state
			elseif msg.modal_quick then
				state.modal = nil
				return state, navigate_to(state, tostring(msg.modal_quick))
			elseif msg.drop_shelf and msg.phase == "drop" and type(msg.carry) == "table" and msg.carry.move_path then
				local src = tostring(msg.carry.move_path)
				local paths = if state.selection[src] ~= nil then selected_paths(state) else { src }
				add_unique(state.shelf, paths)
				return state
			elseif msg.drop_into and msg.phase == "drop" and msg.from == "browser" and type(msg.carry) == "table" and msg.carry.move_path then
				local src = tostring(msg.carry.move_path)
				local dest = tostring(msg.drop_into)
				-- Dragging a selected row carries the whole selection.
				local sources = if state.selection[src] ~= nil then selected_paths(state) else { src }
				sources = remove_paths(sources, { dest })
				if #sources > 0 then
					local action = if msg.alt then "copy" else "drop"
					return state, { { to = "provider:fs", msg = { [action] = { sources = sources, dest_dir = dest } } } }
				end
				return
			elseif msg.shelf_remove then
				state.shelf = remove_paths(state.shelf, { tostring(msg.shelf_remove) })
				return state
			elseif (msg.external_drop or msg.drop_into) and type(msg.paths) == "table" and #msg.paths > 0 and state.current ~= "" then
				return state, { { to = "provider:fs", msg = { copy = { sources = msg.paths, dest_dir = msg.drop_into or state.current } } } }
			elseif msg.tool ~= nil then
				state.tool = msg.tool or nil
				return state, tool_sends(state)
			elseif msg.viewport == "icons" and state.mode == "icons" then
				if not state.viewport or state.viewport.cols ~= msg.cols then state.preferred_col = nil end
				state.viewport = msg
				return state, demand(state, {})
			elseif msg.zoom_tiles and state.mode == "icons" then
				state.tile_size = math.clamp(state.tile_size * (1 + (tonumber(msg.zoom) or 0)), 96, 180)
				return state
			elseif msg.scrub then
				state.scrub = if msg.phase == "leave" then nil else { path = msg.scrub, frac = math.clamp((msg.x or 0) / math.max(1, msg.width or 1), 0, 1) }
				return state
			elseif msg.strip then
				local offset = math.max(0, math.floor((tonumber(msg.x) or 0) / 108))
				if offset ~= state.strip then
					state.strip = offset
					return state, demand(state, {})
				end
				return
			elseif msg.inspector ~= nil then
				state.inspector = msg.inspector == true
				local sends = preview_sends(state)
				if state.inspector and #sends == 0 then
					table.insert(sends, { to = "inspector", msg = { expected = state.selected or false } })
				end
				return state, sends
			elseif msg.mode then
				local had_thumbnails = state.mode == "icons" or state.mode == "gallery"
				local was_columns = state.mode == "columns"
				state.preferred_col = nil
				state.mode = tostring(msg.mode)
				state.reveal = state.index
				local sends = if state.mode == "gallery" and not state.selected and #entries > 0 then select_entry(state, 1, true) else preview_sends(state)
				if was_columns ~= (state.mode == "columns") then
					table.insert(sends, { to = "provider:fs", msg = { watch = watch_payload(state, state.current) } })
				end
				if had_thumbnails and state.mode ~= "icons" and state.mode ~= "gallery" then
					table.insert(sends, { to = "provider:fs", msg = { thumbs = false } })
				end
				return state, demand(state, sends)
			elseif msg.tile_size ~= nil then
				state.tile_size = tonumber(msg.value) or state.tile_size
				return state
			elseif msg.go then
				return state, navigate_to(state, tostring(msg.go))
			elseif msg.filter ~= nil then
				local query = tostring(msg.filter)
				if query == state.filter then return end
				state.restore = nil
				state.filter = query
				state.strip = 0
				state.pending = true
				entries = {}
				local sends = clear_selection(state)
				table.insert(sends, { to = "provider:fs", msg = { filter = query } })
				return state, sends
			elseif msg.ctx_open then
				local target = tostring(msg.ctx_open)
				local col_dir = if msg.col_dir then tostring(msg.col_dir) else state.current
				local index = tonumber(msg.index) or 0
				if col_dir ~= state.current and col_dir ~= "" then
					state.pending_select = target
					local sends = navigate_to(state, col_dir)
					state.context_path = target
					return state, sends
				end
				state.context_path = target
				if state.selection[target] == nil then
					local entry = entries[index]
					if entry and entry.path == target then
						return state, select_entry(state, index, false)
					end
				end
				return state
			elseif msg.col_pick then
				state.context_path = nil
				local target = tostring(msg.col_pick)
				local col_dir = tostring(msg.col_dir or "")
				local index = tonumber(msg.col_index) or 0
				if col_dir == state.current then
					local entry = entries[index]
					if not entry or entry.path ~= target then
						return
					end
					return state, select_entry(state, index, false)
				elseif col_dir ~= "" then
					state.pending_select = target
					return state, navigate_to(state, col_dir)
				end
			elseif msg.pick then
				state.context_path = nil
				local id = tostring(msg.pick)
				local index = tonumber(msg.index) or 0
				local entry = entries[index]
				if not entry or entry.path ~= id then
					return
				end
				local mode = if msg.toggle or msg.secondary or msg.meta or msg.ctrl then "toggle" elseif msg.range or msg.shift then "range" else nil
				if mode then
					return state, select_entry(state, index, false, mode)
				end
				if state.selected == id and entry.dir and next(state.selection, (next(state.selection))) == nil then
					return state, navigate_to(state, entry.path)
				end
				return state, select_entry(state, index, false)
			elseif msg.select_toggle or msg.select_range then
				local id = tostring(msg.select_toggle or msg.select_range)
				local index = tonumber(msg.index) or 0
				local entry = entries[index]
				if not entry or entry.path ~= id then
					return
				end
				return state, select_entry(state, index, false, if msg.select_toggle then "toggle" else "range")
			elseif msg.sort then
				local col = tostring(msg.sort)
				if state.sort == col then
					state.descending = not state.descending
				else
					state.sort = col
					state.descending = false
				end
				return state, { { to = "provider:fs", msg = { sort = state.sort, descending = state.descending } } }
			end
		end
	end,

	view = function(state: State, app)
		local fs = app.fs
		local current = fs and fs.path or state.current
		local dirs = fs and fs.directories or {}
		local dir = dirs[current]
		local preview = fs and fs.preview
		if preview and preview.path ~= state.selected then preview = nil end

		if dir and dir.error then
			return ui.column {
				grow = true,
				justify = "center",
				align = "center",
				padding = "large",
				gap = "small",
				ui.icon { "folder-x", size = "large", tone = "muted" },
				ui.text { "Cannot open folder", weight = "semibold" },
				ui.text { tostring(dir.error), size = "small", tone = "muted" },
				ui.button { "Go Up", icon = "arrow-up", small = true, variant = "outline", msg = "up" },
			}
		end

		if not state.pending and dir and dir.entries then
			entries = dir.entries
		end
		local visible = if not state.pending and dir then dir.entries or {} else entries
		local empty_msg = if state.pending then "Loading…" elseif state.filter ~= "" then "No matching items" else "Empty folder"
		local content

		local sel_count = #selected_paths(state)
		if state.mode == "icons" then
			local win_w = (app.window and app.window.width) or 1200
			content = cabinet_icons {
				entries = visible,
				thumbnails = (fs and fs.thumbnails) or {},
				covers = fs and fs.covers,
				scrub = state.scrub,
				selected = state.selected,
				selection = state.selection,
				selection_count = sel_count,
				context_path = state.context_path,
				reveal = state.reveal,
				tile_size = state.tile_size,
				pane_width = math.max(320, win_w - 236 - (if state.tool then 380 elseif state.inspector then 280 else 0)),
				empty = empty_msg,
			}
		elseif state.mode == "columns" then
			local chain = {}
			local ancestors = ancestor_paths(current, fs and fs.home or state.home)
			for i, anc in ancestors do
				local next_child = if i < #ancestors then ancestors[i + 1] else current
				local anc_dir = dirs[anc]
				table.insert(chain, {
					path = anc,
					active_child = next_child,
					is_active = false,
					loading = anc_dir == nil or anc_dir.loading == true,
					entries = (anc_dir and anc_dir.entries) or {},
				})
			end
			table.insert(chain, {
				path = current,
				active_child = state.selected,
				is_active = true,
				loading = state.pending,
				selection = state.selection,
				entries = visible,
			})
			local selected_is_dir = state.selected_entry ~= nil and state.selected_entry.dir == true and state.selected ~= nil and state.selected ~= current
			if selected_is_dir and state.selected then
				local child_dir = dirs[state.selected]
				table.insert(chain, {
					path = state.selected,
					active_child = nil,
					is_active = false,
					loading = child_dir == nil or child_dir.loading == true,
					entries = (child_dir and child_dir.entries) or {},
				})
			end
			content = cabinet_columns {
				chain = chain,
				reveal = state.reveal,
				context_path = state.context_path,
				selection_count = sel_count,
				preview = if selected_is_dir then nil else preview,
			}
		elseif state.mode == "gallery" then
			content = cabinet_gallery {
				entries = visible,
				thumbnails = (fs and fs.thumbnails) or {},
				covers = fs and fs.covers,
				selected = state.selected,
				selection = state.selection,
				selection_count = sel_count,
				context_path = state.context_path,
				preview = preview,
				index = state.index,
				reveal = state.reveal,
				offset = state.strip,
				width = app.window and app.window.width,
				empty = empty_msg,
			}
		else
			content = cabinet_list {
				entries = visible,
				listing = state.listing,
				index = state.index,
				selected = state.selected,
				selection = state.selection,
				selection_count = sel_count,
				context_path = state.context_path,
				reveal = state.reveal,
				sort = state.sort,
				descending = state.descending,
				empty = empty_msg,
			}
		end

		local overlays: { any } = {}
		if state.quicklook and preview then
			local idx = state.index or 1
			table.insert(overlays, cabinet_quicklook {
				preview = preview,
				position = tostring(idx) .. " of " .. tostring(#visible),
			})
		end
		if state.modal then
			table.insert(overlays, cabinet_modal {
				kind = state.modal,
				value = state.modal_value,
				target_name = state.modal_target_name,
			})
		end

		local banner_el = if fs and fs.error and fs.error ~= "" then cabinet_error { message = tostring(fs.error) } else nil
		local shelf_el: Child = nil
		if state.shelf_open then
			shelf_el = cabinet_shelf {
				items = state.shelf,
				selected_count = #selected_paths(state),
				current = state.current,
			}
		end

		return ui.column {
			grow = true,
			gap = "none",
			drop = { external_drop = true },
			banner_el,
			content,
			shelf_el,
			table.unpack(overlays),
		}
	end,
}
