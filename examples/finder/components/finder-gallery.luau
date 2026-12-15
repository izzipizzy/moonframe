-- Gallery view for Finder: large centered preview stage over a horizontal
-- filmstrip of items in the current folder.

local file_icon = use "file-icon"

local IMAGE_EXTS = { png = true, jpg = true, jpeg = true, gif = true, webp = true }

local function is_image(entry: any): boolean
	return not entry.dir and entry.extension ~= nil and IMAGE_EXTS[entry.extension] == true
end

return component {
	title = "Finder Gallery View",
	category = "Data",
	icon = "gallery-horizontal",
	description = "Large preview stage over a scrollable thumbnail filmstrip.",
	when = "Finder's Gallery view.",
	props = {
		entries = "list of directory entries",
		selected = "selected entry path",
		preview = "active preview object from app.fs.preview",
		empty = "message when folder has no items",
	},
	example = { entries = {} },
	build = function(props: any)
		local entries = props.entries or {}
		local selected = props.selected
		local preview = props.preview

		if #entries == 0 then
			return ui.column {
				grow = true,
				justify = "center",
				align = "center",
				padding = "large",
				gap = "small",
				ui.icon { "image", size = "large", tone = "muted" },
				ui.text { props.empty or "Empty folder", tone = "muted" },
			}
		end

		local stage
		if preview and preview.preview_kind == "image" then
			stage = ui.column {
				grow = true,
				justify = "center",
				align = "center",
				padding = "large",
				gap = "small",
				ui.image { src = preview.path, fit = "contain", height = 420 },
				ui.text {
					(preview.name or "") .. " · " .. (preview.size_label or ""),
					size = "small",
					tone = "muted",
				},
			}
		elseif preview and preview.preview_kind == "text" and preview.text then
			stage = ui.column {
				grow = true,
				padding = "large",
				gap = "small",
				ui.column {
					grow = true,
					scroll = "y",
					padding = "normal",
					surface = "muted",
					border = "all",
					style = { radius = 10 },
					ui.text { string.sub(preview.text, 1, 2400), size = "small", style = { font = "mono" } },
				},
				ui.text {
					(preview.name or "") .. " · " .. (preview.size_label or ""),
					size = "small",
					tone = "muted",
				},
			}
		else
			local active_entry = entries[1]
			for _, e in entries do
				if e.path == selected then
					active_entry = e
					break
				end
			end
			stage = ui.column {
				grow = true,
				justify = "center",
				align = "center",
				padding = "large",
				gap = "normal",
				ui.column {
					width = 160,
					height = 120,
					justify = "center",
					align = "center",
					surface = "muted",
					border = "all",
					style = { radius = 12 },
					file_icon { name = active_entry.name, dir = active_entry.dir },
				},
				ui.text { active_entry.name, weight = "semibold", size = "large" },
				ui.text {
					(active_entry.kind or "Item") .. " — " .. (active_entry.size_label or "—"),
					size = "small",
					tone = "muted",
				},
			}
		end

		local strip = {}
		local limit = math.min(#entries, 60)
		for i = 1, limit do
			local entry = entries[i]
			local is_sel = selected == entry.path or (not selected and i == 1)
			local thumb
			if is_image(entry) then
				thumb = ui.column {
					width = 96,
					height = 60,
					surface = "background",
					style = { radius = 5 },
					ui.image { src = entry.path, fit = "cover", width = 96, height = 60 },
				}
			else
				thumb = ui.column {
					width = 96,
					height = 60,
					justify = "center",
					align = "center",
					surface = "background",
					style = { radius = 5 },
					file_icon { name = entry.name, dir = entry.dir },
				}
			end

			table.insert(strip, ui.column {
				width = 108,
				padding = "none",
				gap = "none",
				align = "center",
				border = is_sel and "all" or nil,
				msg = { pick = entry.path },
				style = {
					padding = 4,
					gap = 4,
					radius = 8,
					background = is_sel and "list-active" or nil,
					border_color = is_sel and "accent" or nil,
				},
				thumb,
				ui.text {
					entry.name,
					size = "small",
					truncate = true,
					tone = is_sel and "accent" or "muted",
				},
			})
		end

		return ui.column {
			grow = true,
			gap = "none",
			stage,
			ui.divider(),
			ui.row {
				scroll = "x",
				gap = "small",
				padding = "small",
				align = "center",
				surface = "muted",
				table.unpack(strip),
			},
		}
	end,
}
