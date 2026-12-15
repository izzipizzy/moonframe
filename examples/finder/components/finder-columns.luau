-- Miller Columns view for Finder: side-by-side directory panes with live
-- drill-down and an inline preview column when a file is selected.

local file_icon = use "file-icon"
local key_values = use "key-values"

local function loose(list: { any }): { any }
	return list
end

local function column_pane(dir_path: string, entries: { any }, active_child: string?, width: number)
	local rows = {}
	for _, entry in entries do
		local is_active = active_child == entry.path
		table.insert(rows, ui.row {
			gap = "small",
			align = "center",
			padding = "none",
			msg = if entry.dir then { go = entry.path } else { pick = entry.path },
			style = {
				padding = { 5, 8 },
				radius = 6,
				background = is_active and "list-active" or nil,
			},
			file_icon { name = entry.name, dir = entry.dir },
			ui.text {
				entry.name,
				size = "small",
				weight = is_active and "semibold" or nil,
				tone = is_active and "accent" or (entry.hidden and "muted" or nil),
				truncate = true,
			},
			ui.spacer(),
			entry.dir and ui.icon { "chevron-right", size = "small", tone = "muted" } or nil,
		})
	end

	if #rows == 0 then
		table.insert(rows, ui.text { "Empty folder", size = "small", tone = "muted" })
	end

	return ui.column {
		width = width,
		border = "right",
		scroll = "y",
		padding = "small",
		gap = "none",
		style = { gap = 2 },
		table.unpack(rows),
	}
end

local function inline_preview(preview: any)
	if not preview then
		return ui.column {
			grow = true,
			justify = "center",
			align = "center",
			padding = "large",
			gap = "small",
			ui.icon { "columns-3", size = "large", tone = "muted" },
			ui.text { "Select a file to preview", size = "small", tone = "muted" },
		}
	end

	local stage
	if preview.preview_kind == "image" then
		stage = ui.column {
			height = 200,
			justify = "center",
			align = "center",
			surface = "muted",
			border = "all",
			style = { radius = 8 },
			ui.image { src = preview.path, fit = "contain", height = 190 },
		}
	elseif preview.preview_kind == "text" and preview.text then
		stage = ui.column {
			height = 200,
			scroll = "y",
			padding = "normal",
			surface = "muted",
			border = "all",
			style = { radius = 8 },
			ui.text { string.sub(preview.text, 1, 1400), size = "small", style = { font = "mono" } },
		}
	else
		stage = ui.column {
			height = 140,
			justify = "center",
			align = "center",
			surface = "muted",
			border = "all",
			style = { radius = 8 },
			file_icon { name = preview.name or "", dir = preview.dir },
		}
	end

	return ui.column {
		grow = true,
		scroll = "y",
		padding = "large",
		gap = "normal",
		stage,
		ui.column {
			gap = "none",
			style = { gap = 2 },
			ui.text { preview.name or "", weight = "semibold", size = "large", truncate = true },
			ui.text { (preview.kind or "Item") .. " — " .. (preview.size_label or "—"), size = "small", tone = "muted" },
		},
		key_values {
			width = 88,
			rows = loose {
				{ "Created", preview.created_label or "—" },
				{ "Modified", preview.modified_label or "—" },
				{ "Where", preview.parent or "—" },
			},
		},
		ui.row {
			gap = "small",
			ui.button {
				if preview.dir then "Open Folder" else "Open",
				icon = "external-link",
				small = true,
				variant = "primary",
				msg = if preview.dir then { go = preview.path } else { open = preview.path },
				to = if preview.dir then "browser" else "provider:fs",
			},
			ui.button { "Quick Look", icon = "eye", small = true, variant = "outline", msg = "quicklook-toggle" },
			ui.button { "Copy Path", icon = "copy", small = true, variant = "ghost", copy = preview.path },
		},
	}
end

return component {
	title = "Finder Miller Columns",
	category = "Data",
	icon = "columns-3",
	description = "Side-by-side Miller columns with live folder drill-down and an inline preview column.",
	when = "Finder's Columns view.",
	props = {
		chain = "ordered list of { path, active_child, entries }",
		preview = "selected file preview table",
	},
	example = { chain = {} },
	build = function(props: any)
		local chain = props.chain or {}
		local panes = {}
		for _, col in chain do
			table.insert(panes, column_pane(col.path, col.entries or {}, col.active_child, 210))
		end
		table.insert(panes, inline_preview(props.preview))

		return ui.row {
			grow = true,
			scroll = "x",
			gap = "none",
			table.unpack(panes),
		}
	end,
}
