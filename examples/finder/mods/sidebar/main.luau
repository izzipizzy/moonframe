-- Left sidebar: Favorites, Locations/Volumes, and Tags.

local sidebar = use "sidebar"

local function loose(list: { any }): { any }
	return list
end

local function nav_row(label: string, icon: string?, active: boolean, path: string, detail: string?, tag_color: string?)
	return ui.row {
		gap = "small",
		align = "center",
		padding = "none",
		msg = { go = path },
		accept = (not tag_color) and { drop_into = path } or nil,
		to = "browser",
		style = {
			padding = { 5, 8 },
			radius = 6,
			background = active and "list-active" or nil,
		},
		tag_color and ui.column {
			width = 8,
			height = 8,
			style = { background = tag_color, radius = 999 },
		} or (icon and ui.icon { icon, size = "small", tone = active and "accent" or "muted" } or nil),
		ui.text {
			label,
			size = "small",
			weight = active and "semibold" or nil,
			tone = active and "accent" or nil,
			truncate = true,
		},
		ui.spacer(),
		detail and detail ~= "" and ui.text { detail, size = "small", tone = "muted" } or nil,
	}
end

return mod {
	view = function(_state, app)
		local fs = app.fs
		local current = fs and fs.path or ""
		local locs = fs and fs.locations

		local fav_items: { any } = { title = "Favorites", id = "favorites" }
		if locs and locs.favorites then
			for _, fav in locs.favorites do
				table.insert(fav_items, nav_row(fav.name, fav.icon, current == fav.path, fav.path, nil, nil))
			end
		end

		local vol_items: { any } = { title = "Locations", id = "locations" }
		if locs and locs.volumes then
			for _, vol in locs.volumes do
				local short_free = vol.free_label and string.gsub(vol.free_label, " available$", "") or ""
				table.insert(vol_items, nav_row(vol.name, vol.icon, current == vol.path, vol.path, short_free, nil))
			end
		end

		local tag_items: { any } = { title = "Tags", id = "tags" }
		if locs and locs.tags then
			for _, tag in locs.tags do
				table.insert(tag_items, nav_row(tag.name, nil, false, current, nil, tag.color))
			end
		end

		return sidebar {
			fill = true,
			sections = loose {
				fav_items,
				vol_items,
				tag_items,
			},
		}
	end,
}
