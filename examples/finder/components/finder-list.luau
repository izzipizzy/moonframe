-- Dense macOS Finder List view: title-case sortable header, 26px rounded-pill
-- zebra rows, filled macOS blue folder icons with disclosure chevrons, and
-- crisp 13px typography.

local file_icon = use "file-icon"

local function mac_folder_icon(selected: boolean)
	local tab_bg = if selected then "#ffffffcc" else "#3b9eff"
	local body_grad = if selected then "180deg, #ffffff, #e2e8f0" else "180deg, #64beff, #2c88ff"
	return ui.column {
		width = 16,
		height = 14,
		gap = "none",
		justify = "end",
		ui.column {
			width = 7,
			height = 3,
			style = { background = tab_bg, radius = 1 },
		},
		ui.column {
			width = 16,
			height = 11,
			style = { gradient = body_grad, radius = 2 },
		},
	}
end

local function sort_header(label: string, col: string, active_sort: string, desc: boolean, width: number?, align: string?, sep: boolean?)
	local is_active = active_sort == col
	local icon = is_active and ui.icon {
		if desc then "chevron-down" else "chevron-up",
		size = "small",
		tone = "muted",
	} or nil

	return ui.row {
		width = width,
		grow = width == nil,
		gap = "small",
		align = "center",
		justify = if align == "right" then "end" else "start",
		border = if sep then "right" else nil,
		msg = { sort = col },
		style = { padding = { 4, 10 } },
		ui.text {
			label,
			size = "small",
			weight = if is_active then "semibold" else "medium",
			tone = if is_active then "normal" else "muted",
		},
		if align ~= "right" then ui.spacer() else nil,
		icon,
	}
end

return component {
	title = "Finder List View",
	category = "Data",
	icon = "list",
	description = "Dense macOS Finder-style file list with rounded zebra rows, blue folders, and sortable columns.",
	when = "Finder's List view.",
	props = {
		entries = "list of directory entries",
		selected = "selected entry path",
		sort = "active sort column",
		descending = "boolean sort direction",
		empty = "empty-folder message",
	},
	example = { entries = {}, sort = "name", descending = false },
	build = function(props: any)
		local entries = props.entries or {}
		local selected = props.selected
		local sort = props.sort or "name"
		local desc = props.descending == true

		local header = ui.row {
			gap = "none",
			align = "center",
			border = "bottom",
			style = { padding = { 2, 12 } },
			sort_header("Name", "name", sort, desc, nil, "left", true),
			sort_header("Date Modified", "modified", sort, desc, 168, "left", true),
			sort_header("Size", "size", sort, desc, 84, "right", true),
			sort_header("Kind", "kind", sort, desc, 152, "left", false),
		}

		if #entries == 0 then
			return ui.column {
				grow = true,
				gap = "none",
				header,
				ui.column {
					grow = true,
					justify = "center",
					align = "center",
					padding = "large",
					gap = "small",
					ui.icon { "folder-open", size = "large", tone = "muted" },
					ui.text { props.empty or "Empty folder", tone = "muted" },
				},
			}
		end

		local list = ui.list {
			grow = true,
			count = #entries,
			row_height = 28,
			row = function(i: number)
				local entry = entries[i]
				if not entry then
					return ui.row { height = 28 }
				end
				local is_sel = selected == entry.path
				local zebra = (i % 2 == 0) and not is_sel
				local row_bg = if is_sel then "accent" elseif zebra then "muted/70" else nil
				local fg_color = if is_sel then "#ffffff" else nil
				local muted_color = if is_sel then "#ffffffcc" else nil

				local icon_el = if entry.dir then mac_folder_icon(is_sel) else file_icon { name = entry.name, dir = false }

				return ui.row {
					height = 28,
					padding = "none",
					align = "center",
					style = { padding = { 1, 10 } },
					ui.row {
						grow = true,
						height = 26,
						gap = "none",
						align = "center",
						msg = { pick = entry.path },
						carry = { move_path = entry.path },
						carry_label = entry.name,
						accept = entry.dir and { drop_into = entry.path } or nil,
						style = {
							padding = { 0, 8 },
							radius = 6,
							background = row_bg,
						},
						ui.row {
							grow = true,
							gap = "small",
							align = "center",
							entry.dir and ui.icon {
								"chevron-right",
								size = "small",
								tone = if is_sel then nil else "muted",
								style = is_sel and { color = "#ffffffcc" } or nil,
							} or ui.column { width = 12, height = 12 },
							icon_el,
							ui.text {
								entry.name,
								size = "normal",
								truncate = true,
								tone = (not is_sel and entry.hidden) and "muted" or nil,
								style = fg_color and { color = fg_color } or nil,
							},
						},
						ui.row {
							width = 168,
							align = "center",
							style = { padding = { 0, 8 } },
							ui.text {
								entry.modified_label or "--",
								size = "normal",
								tone = if is_sel then nil else "muted",
								truncate = true,
								style = muted_color and { color = muted_color } or nil,
							},
						},
						ui.row {
							width = 84,
							align = "center",
							justify = "end",
							style = { padding = { 0, 8 } },
							ui.text {
								entry.size_label or "--",
								size = "normal",
								tone = if is_sel then nil else "muted",
								style = muted_color and { color = muted_color } or nil,
							},
						},
						ui.row {
							width = 152,
							align = "center",
							style = { padding = { 0, 8 } },
							ui.text {
								entry.kind or "Document",
								size = "normal",
								tone = if is_sel then nil else "muted",
								truncate = true,
								style = muted_color and { color = muted_color } or nil,
							},
						},
					},
				}
			end,
		}

		return ui.column {
			grow = true,
			gap = "none",
			header,
			list,
		}
	end,
}
