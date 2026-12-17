local cabinet_operations = use "cabinet-operations"
local cabinet_list = use "cabinet-list"
local cabinet_views = use "cabinet-views"
local cabinet_error = use "cabinet-error"
local cabinet_quicklook = use "cabinet-quicklook"
local cabinet_modal = use "cabinet-modal"
local cabinet_shelf = use "cabinet-shelf"

return component {
	title = "Cabinet Browser",
	category = "Data",
	icon = "folder",
	description = "Folder contents, transfers and preview controls.",
	when = "Browsing a directory.",
	props = { state = "active browser", fs = "filesystem snapshot", entries = "visible rows", count = "selection size", ancestors = "parent columns" },
	example = { state = { current = "/", mode = "list", filter = "", selection = {} }, entries = {}, count = 0 },
	build = function(props: any)
		local state = props.state
		local app = props
		local fs = app.fs
		local current = fs and fs.path or state.current
		local dirs = fs and fs.directories or {}
		local dir = dirs[current]
		local preview = fs and fs.preview
		if preview and preview.path ~= state.selected then preview = nil end

		local operations = if fs and (fs.operation or fs.chooser) then cabinet_operations {
			job = fs.operation, choice = fs.chooser, details = state.details,
		} else nil
		if dir and dir.error then
			return ui.column {
				grow = true,
				justify = "center",
				align = "center",
				padding = "large",
				gap = "small",
				operations,
				ui.icon { "folder-x", size = "large", tone = "muted" },
				ui.text { "Cannot open folder", weight = "semibold" },
				ui.text { tostring(dir.error), size = "small", tone = "muted" },
				ui.button { "Go Up", icon = "arrow-up", small = true, variant = "outline", msg = "up" },
			}
		end

		local visible = if not state.pending and dir then dir.entries or {} else props.entries
		local empty_msg = if state.pending then "Loading…" elseif state.filter ~= "" then "No matching items" else "Empty folder"
		local sel_count = props.count
		local content = if state.mode == "list" then cabinet_list {
			entries = visible,
			listing = state.listing,
			index = state.index,
			selected = state.selected,
			selection = state.selection,
			selection_count = sel_count,
			context_path = state.context_path,
			reveal = state.scroll or state.reveal,
			sort = state.sort,
			descending = state.descending,
			empty = empty_msg,
		} else cabinet_views {
			state = state, fs = fs, listing = visible, empty = empty_msg, count = sel_count,
			ancestors = props.ancestors,
			preview = preview, width = app.window and app.window.width,
		}

		local overlays: { any } = {}
		if state.quicklook and preview then
			local idx = state.index or 1
			table.insert(overlays, cabinet_quicklook {
				preview = preview,
				image = fs.thumbnails and fs.thumbnails[preview.path],
				position = tostring(idx) .. " of " .. tostring(#visible),
			})
		end
		if state.modal then
			table.insert(overlays, cabinet_modal {
				kind = state.modal,
				suggestions = fs and fs.suggestions,
				value = state.modal_value,
				target_name = state.modal_target_name,
			})
		end

		local banner_el = if fs and fs.error and fs.error ~= "" then cabinet_error { message = tostring(fs.error) } else nil
		local shelf_el: Child = nil
		if state.shelf_open then
			shelf_el = cabinet_shelf {
				items = state.shelf,
				selected_count = props.count,
				current = state.current,
			}
		end

		return ui.column {
			grow = true,
			gap = "none",
			drop = { external_drop = true }, accept = { drop_background = true },
			banner_el,
			operations,
			content,
			shelf_el,
			table.unpack(overlays),
		}
	end,
}
