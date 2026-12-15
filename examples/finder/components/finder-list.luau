-- Dense macOS Finder List view: title-case sortable header, 24px rounded-pill
-- zebra rows, filled macOS blue folder icons with disclosure chevrons, and
-- crisp 13px typography.

local file_icon = use "file-icon"

local function mac_folder_icon(selected: boolean)
	local tab_bg = if selected then "#ffffffcc" else "#58b6ff"
	local body_grad = if selected then "180deg, #ffffff, #e2e8f0" else "180deg, #72c8ff, #389bf8"
	return ui.column {
		width = 17,
		height = 13,
		gap = "none",
		justify = "end",
		ui.column {
			width = 7,
			height = 2,
			style = { background = tab_bg, radius = 1 },
		},
		ui.column {
			width = 17,
			height = 11,
			style = { gradient = body_grad, radius = 2 },
		},
	}
end

local function sort_header(label: string, col: string, active_sort: string, desc: boolean, width: number?, align: string?, sep: boolean?, pad_left: number?)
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
		style = { padding = { 4, 10, 4, pad_left or 10 } },
		ui.text {
			label,
			size = "small",
			weight = "medium",
			tone = "muted",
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
			sort_header("Name", "name", sort, desc, nil, "left", true, 46),
			sort_header("Date Modified", "modified", sort, desc, 176, "left", true, nil),
			sort_header("Size", "size", sort, desc, 84, "right", true, nil),
			sort_header("Kind", "kind", sort, desc, 144, "left", false, nil),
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

		-- Fixed-width containers keep the metadata aligned with the sort header.
		local function cell(text: string, width: number, right: boolean, active: boolean)
			local tone: Tone? = if active then nil else "muted"
			return ui.row {
				width = width,
				align = "center",
				justify = if right then "end" else "start",
				style = { padding = { 0, 8 } },
				ui.text {
					text, size = "normal", tone = tone, truncate = true,
					style = if active then { color = "#ffffffcc" } else nil,
				},
			}
		end

		local function build_row(i: number)
			local entry = entries[i]
			local active = selected == entry.path
			local tone: Tone? = if active then nil else "muted"
			local color = if active then "#ffffffcc" else nil
			local accept: Data = if entry.dir then { drop_into = entry.path } else nil
			return ui.row {
				height = 22,
				gap = "none",
				align = "center",
				msg = { pick = entry.path, index = i },
				carry = { move_path = entry.path },
				carry_label = entry.name,
				accept = accept,
				style = {
					margin = { 1, 10 },
					padding = { 0, 8 },
					radius = 6,
					background = if active then "accent" elseif i % 2 == 0 then "muted/70" else nil,
				},
				ui.row {
					grow = true,
					gap = "small",
					align = "center",
					style = if entry.dir then nil else { padding = { 0, 0, 0, 16 } },
					entry.dir and ui.icon { "chevron-right", size = "small", tone = tone, style = { color = color } } or nil,
					if entry.dir then mac_folder_icon(active) else file_icon { name = entry.name, dir = false },
					ui.text {
						entry.name,
						size = "normal",
						truncate = true,
						tone = if entry.hidden then tone else nil,
						style = if active then { color = "#ffffff" } else nil,
					},
				},
				cell(entry.modified_label or "--", 176, false, active),
				cell(entry.size_label or "--", 84, true, active),
				cell(entry.kind or "Document", 144, false, active),
			}
		end

		local list = ui.list {
			grow = true,
			id = "finder-list",
			count = #entries,
			scroll_to = props.reveal,
			row_height = 24,
			row = function(i: number)
				return ui.memo(`finder-row-{i % 128}`, { props.listing or entries, i, props.index == i }, function()
					return build_row(i)
				end)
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
