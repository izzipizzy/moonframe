-- Miller Columns view for Cabinet: dense macOS columns with gradient blue
-- folders, neutral ancestor highlights, blue active selection, and an inline
-- preview column on the right.

local file_icon = use "file-icon"
local key_values = use "key-values"

local function loose(list: { any }): { any }
	return list
end

local function mac_folder_small(selected: boolean)
	local tab_bg = if selected then "#ffffffcc" else "#3b9eff"
	local body_grad = if selected then "180deg, #ffffff, #e2e8f0" else "180deg, #64beff, #2c88ff"
	return ui.column {
		width = 16,
		height = 14,
		gap = "none",
		justify = "end",
		ui.column { width = 7, height = 3, style = { background = tab_bg, radius = 1 } },
		ui.column { width = 16, height = 11, style = { gradient = body_grad, radius = 2 } },
	}
end

local function mac_folder_preview()
	return ui.column {
		width = 96,
		height = 76,
		gap = "none",
		justify = "end",
		ui.column { width = 38, height = 12, style = { background = "#3b9eff", radius = 4 } },
		ui.column {
			width = 96,
			height = 66,
			style = {
				gradient = "180deg, #68c1ff, #2784ff",
				radius = 8,
				shadow = { color = "#000000/18", y = 4, blur = 12 },
			},
		},
	}
end

local function column_pane(entries: { any }, active_child: string?, is_leaf: boolean, width: number, id: string, reveal: number?)
	local function row(i: number)
		local entry = entries[i]
		local is_active = active_child == entry.path
		local is_blue = is_active and is_leaf
		local row_bg = if is_blue then "accent" elseif is_active then "secondary" else nil
		local fg_style: Style? = if is_blue then { color = "#ffffff" } else nil
		local chev_style: Style? = if is_blue then { color = "#ffffffcc" } else nil
		local item_weight: Weight? = if is_active then "medium" else nil
		local item_tone: Tone? = if not is_blue and entry.hidden then "muted" else nil
		local chev_tone: Tone? = if is_blue then nil else "muted"

		return ui.row {
			gap = "small",
			align = "center",
			padding = "none",
			msg = if entry.dir then { go = entry.path } else { pick = entry.path, index = i },
			style = {
				padding = { 5, 8 },
				radius = 6,
				background = row_bg,
			},
			if entry.dir then mac_folder_small(is_blue) else file_icon { name = entry.name, dir = false },
			ui.text {
				entry.name,
				size = "normal",
				weight = item_weight,
				tone = item_tone,
				truncate = true,
				style = fg_style,
			},
			ui.spacer(),
			entry.dir and ui.icon {
				"chevron-right",
				size = "small",
				tone = chev_tone,
				style = chev_style,
			} or nil,
		}
	end

	return ui.column {
		width = width,
		border = "right",
		padding = "small",
		if #entries == 0 then ui.text { "Empty folder", size = "small", tone = "muted" }
		else ui.list {
			id = "column-" .. id,
			grow = true,
			row_height = 30,
			count = #entries,
			row = row,
			scroll_to = if is_leaf then reveal else nil,
		},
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
			ui.text { "Select an item to preview", size = "normal", tone = "muted" },
		}
	end

	local stage
	if preview.preview_kind == "image" then
		stage = ui.column {
			height = 210,
			justify = "center",
			align = "center",
			ui.image { src = tostring(preview.path), fit = "contain", height = 200 },
		}
	elseif preview.preview_kind == "text" and preview.text then
		stage = ui.column {
			height = 210,
			scroll = "y",
			padding = "normal",
			surface = "muted",
			border = "all",
			style = { radius = 8 },
			ui.text { string.sub(preview.text, 1, 1400), size = "small", style = { font = "mono" } },
		}
	elseif preview.dir then
		stage = ui.column {
			height = 140,
			justify = "center",
			align = "center",
			mac_folder_preview(),
		}
	else
		stage = ui.column {
			height = 140,
			justify = "center",
			align = "center",
			ui.column {
				width = 84,
				height = 104,
				justify = "center",
				align = "center",
				surface = "muted",
				border = "all",
				style = { radius = 8 },
				file_icon { name = preview.name or "", dir = false },
			},
		}
	end

	local rows = loose {
		{ "Created", preview.created_label or "--" },
		{ "Modified", preview.modified_label or "--" },
		{ "Where", preview.parent or "--" },
	}
	if preview.item_count ~= nil then
		local n = preview.item_count
		table.insert(rows, 1, { "Contains", tostring(n) .. (if n == 1 then " item" else " items") })
	end

	local subtitle = if preview.dir then (preview.kind or "Folder") else ((preview.kind or "Item") .. " — " .. (preview.size_label or "--"))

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
			ui.text { subtitle, size = "small", tone = "muted" },
		},
		ui.divider(),
		key_values { width = 80, rows = rows },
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
	title = "Cabinet Miller Columns",
	category = "Data",
	icon = "columns-3",
	description = "Side-by-side macOS Miller columns with live folder drill-down and an inline preview column.",
	when = "Cabinet's Columns view.",
	props = {
		chain = "ordered list of { path, active_child, entries }",
		preview = "selected file preview table",
	},
	example = { chain = {} },
	build = function(props: any)
		local chain = props.chain or {}
		local panes: { Child } = {}
		for i, col in chain do
			table.insert(panes, column_pane(col.entries or {}, col.active_child, i == #chain, 224, tostring(i), props.reveal))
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
