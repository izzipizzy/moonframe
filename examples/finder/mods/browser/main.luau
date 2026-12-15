-- Main file browser: List, Icons, Miller Columns, and Gallery views,
-- navigation history, live filename filter, keyboard nav, and Quick Look.

local table_view = use "table"
local file_icon = use "file-icon"
local finder_icons = use "finder-icons"
local finder_columns = use "finder-columns"
local finder_gallery = use "finder-gallery"
local finder_quicklook = use "finder-quicklook"
local finder_modal = use "finder-modal"

type State = {
	mode: string,
	tile_size: number,
	quicklook: boolean,
	modal: string?,
	modal_value: string,
	modal_target: string?,
	modal_target_name: string?,
	clipboard: { string },
	current: string,
	home: string,
	history: { string },
	history_idx: number,
	selected: string?,
	selected_entry: any,
	filter: string,
	sort: string,
	descending: boolean,
	show_hidden: boolean,
	entries: { any },
}

local function loose(list: { any }): { any }
	return list
end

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

-- Up to 3 ancestor directories leading down to `current`, for Miller columns.
local function ancestor_paths(current: string, home: string): { string }
	if current == "" or current == "/" then
		return {}
	end
	local chain = {}
	local cursor = current
	for _ = 1, 2 do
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

local function filtered_entries(entries: { any }, query: string): { any }
	if query == "" then
		return entries
	end
	local needle = string.lower(query)
	local out = {}
	for _, entry in entries do
		if string.find(string.lower(entry.name), needle, 1, true) then
			table.insert(out, entry)
		end
	end
	return out
end

local function find_entry(entries: { any }, path: string?): (number?, any)
	if not path then
		return nil, nil
	end
	for i, entry in entries do
		if entry.path == path then
			return i, entry
		end
	end
	return nil, nil
end

local function watch_payload(state: State, path: string): { string }
	if state.mode == "columns" then
		return ancestor_paths(path, state.home)
	end
	return {}
end

local function navigate_to(state: State, path: string, push_history: boolean)
	if path == "" then
		return {}
	end
	if push_history and path ~= state.current then
		while #state.history > state.history_idx do
			table.remove(state.history)
		end
		table.insert(state.history, path)
		state.history_idx = #state.history
	end
	state.current = path
	state.selected = nil
	state.selected_entry = nil
	state.quicklook = false
	return {
		{ to = "provider:fs", msg = { open_dir = path, watch = watch_payload(state, path), preview = false } },
		{ to = "statusbar", msg = { selected = false } },
	}
end

local function select_entry(state: State, entry: any)
	state.selected = entry.path
	state.selected_entry = entry
	return {
		{ to = "provider:fs", msg = { preview = entry.path } },
		{ to = "statusbar", msg = { selected = entry } },
	}
end

return mod {
	subscribe = { "provider/fs" },

	keys = {
		["up"] = "move-up",
		["down"] = "move-down",
		["left"] = "step-prev",
		["right"] = "step-next",
		["secondary-y"] = "quicklook-toggle",
		["escape"] = "quicklook-close",
		["enter"] = "open-selected",
		["secondary-down"] = "open-selected",
		["secondary-up"] = "up",
		["secondary-["] = "back",
		["secondary-]"] = "forward",
		["secondary-shift-."] = "toggle-hidden",
		["secondary-shift-n"] = "new-folder-open",
		["secondary-shift-g"] = "goto-open",
		["secondary-d"] = "duplicate-selected",
		["secondary-backspace"] = "trash-selected",
		["secondary-c"] = "copy-selected",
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
			current = "",
			home = "",
			history = {},
			history_idx = 0,
			selected = nil,
			selected_entry = nil,
			filter = "",
			sort = "name",
			descending = false,
			show_hidden = false,
			entries = {},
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
					state.history = { fs.path }
					state.history_idx = 1
				end
				state.current = fs.path
			end
			state.sort = fs.sort or state.sort
			state.descending = fs.descending == true
			state.show_hidden = fs.show_hidden == true
			local dir = fs.directories and fs.directories[state.current]
			state.entries = (dir and dir.entries) or {}
			if state.selected then
				local _, found = find_entry(state.entries, state.selected)
				state.selected_entry = found
				if not found then
					state.selected = nil
					state.quicklook = false
				end
			end
			return state
		end

		if msg == "back" then
			if state.history_idx > 1 then
				state.history_idx -= 1
				return state, navigate_to(state, state.history[state.history_idx], false)
			end
			return
		elseif msg == "forward" then
			if state.history_idx < #state.history then
				state.history_idx += 1
				return state, navigate_to(state, state.history[state.history_idx], false)
			end
			return
		elseif msg == "up" then
			local parent = parent_dir(state.current)
			if parent ~= state.current then
				return state, navigate_to(state, parent, true)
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
				return state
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
				return state, navigate_to(state, value, true)
			elseif kind == "mkdir" then
				return state, { { to = "provider:fs", msg = { mkdir = { parent = state.current, name = value } } } }
			elseif kind == "rename" and target and value ~= "" then
				return state, { { to = "provider:fs", msg = { rename = { path = target, name = value } } } }
			end
			return state
		elseif msg == "duplicate-selected" then
			if state.selected then
				return state, { { to = "provider:fs", msg = { duplicate = state.selected } } }
			end
			return
		elseif msg == "trash-selected" then
			if state.selected then
				local path = state.selected
				state.selected = nil
				state.selected_entry = nil
				state.quicklook = false
				return state, {
					{ to = "provider:fs", msg = { trash = { path } } },
					{ to = "statusbar", msg = { selected = false } },
				}
			end
			return
		elseif msg == "copy-selected" then
			if state.selected then
				state.clipboard = { state.selected }
				return state
			end
			return
		elseif msg == "paste-here" then
			if #state.clipboard > 0 and state.current ~= "" then
				return state, { { to = "provider:fs", msg = { copy = { sources = state.clipboard, dest_dir = state.current } } } }
			end
			return
		elseif msg == "move-here" then
			if #state.clipboard > 0 and state.current ~= "" then
				local sources = state.clipboard
				state.clipboard = {}
				return state, { { to = "provider:fs", msg = { move = { sources = sources, dest_dir = state.current } } } }
			end
			return
		elseif msg == "quicklook-toggle" then
			if state.quicklook then
				state.quicklook = false
				return state
			end
			local visible = filtered_entries(state.entries, state.filter)
			if #visible == 0 then
				return
			end
			local entry = state.selected_entry or visible[1]
			state.quicklook = true
			return state, select_entry(state, entry)
		elseif msg == "move-up" or msg == "move-down" or msg == "step-prev" or msg == "step-next" then
			if (msg == "step-prev" or msg == "step-next") and not state.quicklook and state.mode ~= "gallery" and state.mode ~= "icons" then
				return
			end
			local visible = filtered_entries(state.entries, state.filter)
			if #visible == 0 then
				return
			end
			local idx = find_entry(visible, state.selected)
			local forward = (msg == "move-down" or msg == "step-next")
			local next_idx = if not idx then 1 elseif forward then math.min(#visible, idx + 1) else math.max(1, idx - 1)
			return state, select_entry(state, visible[next_idx])
		elseif msg == "open-selected" then
			local entry = state.selected_entry
			if not entry then
				return
			end
			if entry.dir then
				return state, navigate_to(state, entry.path, true)
			end
			return state, { { to = "provider:fs", msg = { open = entry.path } } }
		elseif type(msg) == "table" then
			if msg.modal_value ~= nil then
				state.modal_value = tostring(msg.modal_value)
				return state
			elseif msg.modal_quick then
				state.modal = nil
				return state, navigate_to(state, tostring(msg.modal_quick), true)
			elseif msg.drop_into and msg.phase == "drop" and type(msg.carry) == "table" and msg.carry.move_path then
				local src = tostring(msg.carry.move_path)
				local dest = tostring(msg.drop_into)
				if src ~= dest then
					return state, { { to = "provider:fs", msg = { move = { sources = { src }, dest_dir = dest } } } }
				end
				return
			elseif msg.external_drop and type(msg.paths) == "table" and #msg.paths > 0 and state.current ~= "" then
				return state, { { to = "provider:fs", msg = { copy = { sources = msg.paths, dest_dir = state.current } } } }
			elseif msg.mode then
				state.mode = tostring(msg.mode)
				local sends = { { to = "provider:fs", msg = { watch = watch_payload(state, state.current) } } }
				if state.mode == "gallery" and not state.selected and #state.entries > 0 then
					for _, s in select_entry(state, state.entries[1]) do
						table.insert(sends, s)
					end
				end
				return state, sends
			elseif msg.tile_size ~= nil then
				state.tile_size = tonumber(msg.tile_size) or state.tile_size
				return state
			elseif msg.go then
				return state, navigate_to(state, tostring(msg.go), true)
			elseif msg.filter ~= nil then
				state.filter = tostring(msg.filter)
				return state
			elseif msg.pick then
				local id = tostring(msg.pick)
				local _, entry = find_entry(state.entries, id)
				if not entry then
					return
				end
				if state.selected == id and entry.dir then
					return state, navigate_to(state, entry.path, true)
				end
				return state, select_entry(state, entry)
			elseif msg.sort then
				local col = tostring(msg.sort)
				if state.sort == col then
					state.descending = not state.descending
				else
					state.sort = col
					state.descending = false
				end
				return state, { { to = "provider:fs", msg = { sort = state.sort, descending = state.descending } } }
			elseif msg.table then
				local ev = msg.table
				if ev.sort then
					local col = tostring(ev.sort)
					if state.sort == col then
						state.descending = not state.descending
					else
						state.sort = col
						state.descending = false
					end
					return state, { { to = "provider:fs", msg = { sort = state.sort, descending = state.descending } } }
				elseif ev.select then
					local id = tostring(ev.select)
					local _, entry = find_entry(state.entries, id)
					if not entry then
						return
					end
					if state.selected == id and entry.dir then
						return state, navigate_to(state, entry.path, true)
					end
					return state, select_entry(state, entry)
				end
			end
		end
	end,

	view = function(state: State, app)
		local fs = app.fs
		local current = fs and fs.path or state.current
		local dirs = fs and fs.directories or {}
		local dir = dirs[current]
		local entries = (dir and dir.entries) or state.entries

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

		local visible = filtered_entries(entries, state.filter)
		local empty_msg = if state.filter ~= "" then "No matching items" else "Empty folder"
		local content

		if state.mode == "icons" then
			content = finder_icons {
				entries = visible,
				selected = state.selected,
				tile_size = state.tile_size,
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
					entries = (anc_dir and anc_dir.entries) or {},
				})
			end
			table.insert(chain, {
				path = current,
				active_child = state.selected,
				entries = visible,
			})
			content = finder_columns {
				chain = chain,
				preview = fs and fs.preview,
			}
		elseif state.mode == "gallery" then
			content = finder_gallery {
				entries = visible,
				selected = state.selected,
				preview = fs and fs.preview,
				empty = empty_msg,
			}
		else
			local rows = {}
			for _, entry in visible do
				table.insert(rows, {
					id = entry.path,
					name = ui.row {
						gap = "small",
						align = "center",
						carry = { move_path = entry.path },
						carry_label = entry.name,
						accept = entry.dir and { drop_into = entry.path } or nil,
						file_icon { name = entry.name, dir = entry.dir },
						ui.text {
							entry.name,
							truncate = true,
							tone = entry.hidden and "muted" or nil,
						},
					},
					modified = entry.modified_label or "—",
					size = entry.size_label or "—",
					kind = entry.kind or "Document",
				})
			end
			content = table_view {
				grow = true,
				zebra = true,
				sortable = true,
				sort = state.sort,
				descending = state.descending,
				selected = state.selected,
				event = "table",
				empty = empty_msg,
				columns = loose {
					{ key = "name", title = "Name" },
					{ key = "modified", title = "Date Modified", width = 160, muted = true },
					{ key = "size", title = "Size", width = 92, align = "right", mono = true, muted = true },
					{ key = "kind", title = "Kind", width = 156, muted = true },
				},
				rows = rows,
			}
		end

		local overlays: { any } = {}
		if state.quicklook and fs and fs.preview then
			local idx = find_entry(visible, state.selected) or 1
			table.insert(overlays, finder_quicklook {
				preview = fs.preview,
				position = tostring(idx) .. " of " .. tostring(#visible),
			})
		end
		if state.modal then
			table.insert(overlays, finder_modal {
				kind = state.modal,
				value = state.modal_value,
				target_name = state.modal_target_name,
			})
		end

		return ui.column {
			grow = true,
			gap = "none",
			drop = { external_drop = true },
			content,
			table.unpack(overlays),
		}
	end,
}
