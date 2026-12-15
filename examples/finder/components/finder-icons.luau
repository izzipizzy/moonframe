-- Icon grid view for Finder: thumbnail tiles for images, file icons for
-- folders and documents, with an adjustable tile size.

local file_icon = use "file-icon"
local slider = use "slider"

local IMAGE_EXTS = { png = true, jpg = true, jpeg = true, gif = true, webp = true }

local function is_image(entry: any): boolean
	return not entry.dir and entry.extension ~= nil and IMAGE_EXTS[entry.extension] == true
end

return component {
	title = "Finder Icon Grid",
	category = "Data",
	icon = "layout-grid",
	description = "Grid of folders, documents, and image thumbnails with an icon-size slider.",
	when = "Finder's Icons view.",
	props = {
		entries = "list of directory entries",
		selected = "selected entry path",
		tile_size = "number (88..168) controlling tile width",
		empty = "message when folder has no items",
	},
	example = { entries = {}, tile_size = 128 },
	build = function(props: any)
		local entries = props.entries or {}
		local selected = props.selected
		local tile_w = math.max(96, math.min(180, props.tile_size or 128))
		local thumb_h = math.floor(tile_w * 0.64)
		local cols = math.max(3, math.floor(860 / (tile_w + 16)))

		if #entries == 0 then
			return ui.column {
				grow = true,
				justify = "center",
				align = "center",
				padding = "large",
				gap = "small",
				ui.icon { "folder-open", size = "large", tone = "muted" },
				ui.text { props.empty or "Empty folder", tone = "muted" },
			}
		end

		local rows = {}
		local i = 1
		while i <= #entries do
			local row_items = {}
			for c = 0, cols - 1 do
				local entry = entries[i + c]
				if not entry then
					break
				end
				local is_sel = selected == entry.path
				local thumb
				if is_image(entry) then
					thumb = ui.column {
						width = tile_w - 16,
						height = thumb_h,
						justify = "center",
						align = "center",
						surface = "muted",
						style = { radius = 6 },
						ui.image { src = entry.path, fit = "cover", width = tile_w - 16, height = thumb_h },
					}
				else
					thumb = ui.column {
						width = tile_w - 16,
						height = thumb_h,
						justify = "center",
						align = "center",
						surface = "muted",
						style = { radius = 6 },
						file_icon { name = entry.name, dir = entry.dir },
					}
				end

				table.insert(row_items, ui.column {
					width = tile_w,
					padding = "small",
					gap = "small",
					align = "center",
					border = is_sel and "all" or nil,
					msg = { pick = entry.path },
					carry = { move_path = entry.path },
					carry_label = entry.name,
					accept = entry.dir and { drop_into = entry.path } or nil,
					style = {
						radius = 8,
						background = is_sel and "list-active" or nil,
						border_color = is_sel and "accent/50" or nil,
					},
					thumb,
					ui.text {
						entry.name,
						size = "small",
						weight = is_sel and "semibold" or nil,
						tone = is_sel and "accent" or (entry.hidden and "muted" or nil),
						truncate = true,
					},
					ui.text {
						if entry.dir then "Folder" else (entry.size_label or "—"),
						size = "small",
						tone = "muted",
					},
				})
			end
			table.insert(rows, ui.row { gap = "normal", align = "start", table.unpack(row_items) })
			i += cols
		end

		return ui.column {
			grow = true,
			gap = "none",
			ui.column {
				grow = true,
				scroll = "y",
				padding = "large",
				gap = "normal",
				table.unpack(rows),
			},
			ui.divider(),
			ui.row {
				padding = "none",
				align = "center",
				justify = "end",
				surface = "muted",
				style = { padding = { 4, 12 } },
				slider {
					label = "Icon Size",
					inline = true,
					min = 96,
					max = 180,
					step = 8,
					value = tile_w,
					label_width = 64,
					width = 180,
					change = { tile_size = 0 },
				},
			},
		}
	end,
}
