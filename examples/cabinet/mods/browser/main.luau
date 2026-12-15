-- Main file browser: List, Icons, Miller Columns, and Gallery views,
-- navigation history, live filename filter, keyboard nav, and Quick Look.

local cabinet_list = use "cabinet-list"
local cabinet_icons = use "cabinet-icons"
local cabinet_columns = use "cabinet-columns"
local cabinet_gallery = use "cabinet-gallery"
local cabinet_quicklook = use "cabinet-quicklook"
local cabinet_modal = use "cabinet-modal"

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
	entries: any,
	listing: {},
	revision: number?,
	index: number?,
	reveal: number?,
	inspector: boolean,
	strip: number,
	requested: string?,
	pending: boolean,
}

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

-- Selection is local. Only a visible preview consumer needs filesystem work.
local function preview_sends(state: State): { any }
	local visible = state.inspector or state.quicklook or state.mode == "columns" or state.mode == "gallery"
	local path = if visible then state.selected else nil
	if path == state.requested then
		return {}
	end
	state.requested = path
	local sends: { any } = { { to = "provider:fs", msg = { preview = path or false } } }
	if state.inspector then
		table.insert(sends, { to = "inspector", msg = { expected = path or false } })
	end
	return sends
end

local function clear_selection(state: State): { any }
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
		return ancestor_paths(path, state.home)
	end
	return {}
end

local function navigate_to(state: State, path: string, push_history: boolean)
	if path == "" then
		return {}
	end
	-- Reopening the current folder can legitimately publish no change.
	if path == state.current then
		return { { to = "provider:fs", msg = { refresh = true } } }
	end
	if push_history and path ~= state.current then
		while #state.history > state.history_idx do
			table.remove(state.history)
		end
		table.insert(state.history, path)
		state.history_idx = #state.history
	end
	state.current = path
	state.entries = {}
	state.strip = 0
	state.pending = true
	local sends = clear_selection(state)
	table.insert(sends, { to = "provider:fs", msg = { open_dir = path, watch = watch_payload(state, path), preview = false } })
	return sends
end

local function select_entry(state: State, index: number, reveal: boolean): { any }
	local entry = state.entries[index]
	if not entry or state.pending then
		return {}
	end
	state.index = index
	state.reveal = if reveal then index else nil
	state.selected = entry.path
	state.selected_entry = entry
	local sends = preview_sends(state)
	table.insert(sends, { to = "statusbar", msg = { selected = { size_label = entry.size_label } } })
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
		["escape"] = "quicklook-close",
		["enter"] = "rename-open",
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
					state.history = { fs.path }
					state.history_idx = 1
				end
				state.current = fs.path
			end
			state.sort = fs.sort or state.sort
			state.descending = fs.descending == true
			state.show_hidden = fs.show_hidden == true
			local dir = fs.directories and fs.directories[state.current]
			state.pending = not dir or dir.loading == true or (fs.filter or "") ~= state.filter
			state.entries = if not state.pending and dir then dir.entries or {} else {}
			-- Tiny identity token: memoized rows must not pin entire old listings.
			local revision = dir and dir.revision
			if revision ~= state.revision then
				state.listing = {}
				state.revision = revision
			end
			-- Never apply an old index to a different file after a refresh.
			if state.selected and state.index then
				local found = state.entries[state.index]
				if not found or found.path ~= state.selected then
					return state, clear_selection(state)
				end
				state.selected_entry = found
			elseif state.mode == "gallery" and #state.entries > 0 then
				return state, select_entry(state, 1, true)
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
				local sends = clear_selection(state)
				table.insert(sends, { to = "provider:fs", msg = { trash = { path } } })
				return state, sends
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
				return state, preview_sends(state)
			end
			if #state.entries == 0 then
				return
			end
			state.quicklook = true
			return state, select_entry(state, state.index or 1, true)
		elseif msg == "move-up" or msg == "move-down" or msg == "step-prev" or msg == "step-next" then
			if (msg == "step-prev" or msg == "step-next") and not state.quicklook and state.mode ~= "gallery" and state.mode ~= "icons" then
				return
			end
			local visible = state.entries
			if #visible == 0 then
				return
			end
			local idx = state.index
			local forward = (msg == "move-down" or msg == "step-next")
			local next_idx = if not idx then 1 elseif forward then math.min(#visible, idx + 1) else math.max(1, idx - 1)
			return state, select_entry(state, next_idx, true)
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
				state.modal_value = tostring(msg.value or msg.modal_value)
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
			elseif msg.strip then
				local offset = math.max(0, math.floor((tonumber(msg.x) or 0) / 108))
				if offset ~= state.strip then
					state.strip = offset
					return state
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
				local was_columns = state.mode == "columns"
				state.mode = tostring(msg.mode)
				state.reveal = state.index
				local sends = if state.mode == "gallery" and not state.selected and #state.entries > 0 then select_entry(state, 1, true) else preview_sends(state)
				if was_columns ~= (state.mode == "columns") then
					table.insert(sends, { to = "provider:fs", msg = { watch = watch_payload(state, state.current) } })
				end
				return state, sends
			elseif msg.tile_size ~= nil then
				state.tile_size = tonumber(msg.value) or state.tile_size
				return state
			elseif msg.go then
				return state, navigate_to(state, tostring(msg.go), true)
			elseif msg.filter ~= nil then
				local query = tostring(msg.filter)
				if query == state.filter then return end
				state.filter = query
				state.strip = 0
				state.pending = true
				state.entries = {}
				local sends = clear_selection(state)
				table.insert(sends, { to = "provider:fs", msg = { filter = query } })
				return state, sends
			elseif msg.pick then
				local id = tostring(msg.pick)
				local index = tonumber(msg.index) or 0
				local entry = state.entries[index]
				if not entry or entry.path ~= id then
					return
				end
				if state.selected == id and entry.dir then
					return state, navigate_to(state, entry.path, true)
				end
				return state, select_entry(state, index, false)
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

		local visible = state.entries
		local empty_msg = if state.pending then "Loading…" elseif state.filter ~= "" then "No matching items" else "Empty folder"
		local content

		if state.mode == "icons" then
			local win_w = (app.window and app.window.width) or 1200
			content = cabinet_icons {
				entries = visible,
				selected = state.selected,
				reveal = state.reveal,
				tile_size = state.tile_size,
				pane_width = math.max(320, win_w - 236),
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
			content = cabinet_columns {
				chain = chain,
				reveal = state.reveal,
				preview = preview,
			}
		elseif state.mode == "gallery" then
			content = cabinet_gallery {
				entries = visible,
				selected = state.selected,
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

		local banner_el: Child = nil
		if fs and fs.error and fs.error ~= "" then
			banner_el = ui.row {
				gap = "small",
				align = "center",
				border = "bottom",
				style = {
					padding = { 6, 14 },
					background = "danger/14",
				},
				ui.icon { "triangle-alert", size = "small", tone = "danger" },
				ui.text { tostring(fs.error), size = "small", tone = "danger", truncate = true },
				ui.spacer(),
				ui.button {
					"Dismiss",
					small = true,
					variant = "ghost",
					msg = { clear_error = true },
					to = "provider:fs",
				},
			}
		end

		return ui.column {
			grow = true,
			gap = "none",
			drop = { external_drop = true },
			banner_el,
			content,
			table.unpack(overlays),
		}
	end,
}
