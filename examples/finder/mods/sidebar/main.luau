-- Left sidebar: macOS Finder-style floating rounded sidebar card with
-- traffic-light inset, crisp 14px typography, blue Favorites icons, clean
-- Locations, and Tags.

local function section_header(title: string)
	return ui.row {
		padding = "none",
		style = { padding = { 14, 10, 4, 10 } },
		ui.text { title, size = "small", weight = "semibold", tone = "muted" },
	}
end

local function normalize_icon(icon: string?): string?
	if icon == "app-window" then
		return "layout-grid"
	end
	return icon
end

local function nav_row(label: string, icon: string?, active: boolean, path: string, blue_icon: boolean, tag_color: string?)
	local resolved = normalize_icon(icon)
	local leading
	if tag_color then
		leading = ui.row {
			width = 20,
			justify = "center",
			align = "center",
			ui.column {
				width = 10,
				height = 10,
				style = { background = tag_color, radius = 999 },
			},
		}
	elseif resolved then
		leading = ui.row {
			width = 20,
			justify = "center",
			align = "center",
			ui.icon {
				resolved,
				size = "normal",
				tone = if blue_icon then "accent" else (if active then "normal" else "muted"),
			},
		}
	end

	local accept_drop: Data = if not tag_color then { drop_into = path } else nil
	local label_weight: Weight? = if active then "medium" else nil

	return ui.row {
		gap = "small",
		align = "center",
		padding = "none",
		msg = { go = path },
		accept = accept_drop,
		to = "browser",
		style = {
			padding = { 6, 10 },
			radius = 8,
			background = active and "secondary" or nil,
		},
		leading,
		ui.text {
			label,
			size = "normal",
			weight = label_weight,
			truncate = true,
		},
	}
end

return mod {
	view = function(_state, app)
		local fs = app.fs
		local current = fs and fs.path or ""
		local locs = fs and fs.locations

		local items: { any } = {
			-- Room for macOS traffic lights at top-left, draggable to move window.
			ui.row { height = 34, drag = true },
		}

		if locs and locs.favorites and #locs.favorites > 0 then
			table.insert(items, section_header("Favorites"))
			for _, fav in locs.favorites do
				table.insert(items, nav_row(fav.name, fav.icon, current == fav.path, fav.path, true, nil))
			end
		end

		if locs and locs.volumes and #locs.volumes > 0 then
			table.insert(items, ui.column { height = 8 })
			table.insert(items, section_header("Locations"))
			for _, vol in locs.volumes do
				table.insert(items, nav_row(vol.name, vol.icon, current == vol.path, vol.path, false, nil))
			end
		end

		if locs and locs.tags and #locs.tags > 0 then
			table.insert(items, ui.column { height = 8 })
			table.insert(items, section_header("Tags"))
			for _, tag in locs.tags do
				table.insert(items, nav_row(tag.name, nil, false, current, false, tag.color))
			end
		end

		return ui.column {
			grow = true,
			padding = "small",
			surface = "background",
			ui.column {
				grow = true,
				scroll = "y",
				surface = "sidebar",
				border = "all",
				gap = "none",
				style = {
					radius = 12,
					padding = { 4, 8, 12, 8 },
				},
				table.unpack(items),
			},
		}
	end,
}
