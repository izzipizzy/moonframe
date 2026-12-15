-- macOS Finder Gallery view: large centered preview stage (gradient blue
-- folder, crisp image, or monospaced document) over a scrollable filmstrip.

local file_icon = use "file-icon"

local IMAGE_EXTS = { png = true, jpg = true, jpeg = true, gif = true, webp = true }

local function is_image(entry: any): boolean
	return not entry.dir and entry.extension ~= nil and IMAGE_EXTS[entry.extension] == true
end

local function mac_folder(w: number, h: number)
	local tab_w = math.floor(w * 0.40)
	local tab_h = math.max(5, math.floor(h * 0.16))
	local body_h = h - tab_h + 2
	return ui.column {
		width = w,
		height = h,
		gap = "none",
		justify = "end",
		ui.column { width = tab_w, height = tab_h, style = { background = "#3b9eff", radius = math.max(2, math.floor(w / 24)) } },
		ui.column {
			width = w,
			height = body_h,
			style = {
				gradient = "180deg, #68c1ff, #2784ff",
				radius = math.max(3, math.floor(w / 14)),
				shadow = { color = "#000000/18", y = 3, blur = 10 },
			},
		},
	}
end

return component {
	title = "Finder Gallery View",
	category = "Data",
	icon = "gallery-horizontal",
	description = "macOS Finder Gallery view with a large preview stage over a scrollable thumbnail filmstrip.",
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

		local active_entry = entries[1]
		for _, e in entries do
			if e.path == selected then
				active_entry = e
				break
			end
		end

		local stage
		if preview and preview.preview_kind == "image" then
			stage = ui.column {
				grow = true,
				justify = "center",
				align = "center",
				padding = "large",
				gap = "small",
				ui.image { src = tostring(preview.path), fit = "contain", height = 400 },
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
		elseif active_entry.dir then
			stage = ui.column {
				grow = true,
				justify = "center",
				align = "center",
				padding = "large",
				gap = "normal",
				mac_folder(140, 110),
				ui.text { active_entry.name, weight = "semibold", size = "large" },
				ui.text { "Folder · " .. (active_entry.modified_label or "--"), size = "small", tone = "muted" },
			}
		else
			stage = ui.column {
				grow = true,
				justify = "center",
				align = "center",
				padding = "large",
				gap = "normal",
				ui.column {
					width = 116,
					height = 144,
					justify = "center",
					align = "center",
					surface = "muted",
					border = "all",
					style = { radius = 10, shadow = { color = "#000000/16", y = 4, blur = 12 } },
					file_icon { name = active_entry.name, dir = false },
				},
				ui.text { active_entry.name, weight = "semibold", size = "large" },
				ui.text {
					(active_entry.kind or "Item") .. " — " .. (active_entry.size_label or "--"),
					size = "small",
					tone = "muted",
				},
			}
		end

		local strip: { Child } = {}
		for i, entry in entries do
			local is_sel = selected == entry.path or (not selected and i == 1)
			local thumb: Child
			if entry.dir then
				thumb = ui.column {
					width = 88,
					height = 60,
					justify = "center",
					align = "center",
					mac_folder(52, 42),
				}
			elseif is_image(entry) then
				thumb = ui.column {
					width = 88,
					height = 60,
					style = { radius = 5 },
					ui.image { src = tostring(entry.path), fit = "cover", width = 88, height = 60 },
				}
			else
				thumb = ui.column {
					width = 88,
					height = 60,
					justify = "center",
					align = "center",
					ui.column {
						width = 40,
						height = 50,
						justify = "center",
						align = "center",
						surface = "background",
						border = "all",
						style = { radius = 4 },
						file_icon { name = entry.name, dir = false },
					},
				}
			end

			local tile_border: Border? = if is_sel then "all" else nil
			local tile_tone: Tone = if is_sel then "normal" else "muted"
			local tile_weight: Weight? = if is_sel then "medium" else nil

			table.insert(strip, ui.column {
				width = 100,
				padding = "none",
				gap = "none",
				align = "center",
				border = tile_border,
				msg = { pick = entry.path },
				style = {
					padding = 4,
					gap = 4,
					radius = 8,
					background = is_sel and "secondary" or nil,
					border_color = is_sel and "accent" or nil,
				},
				thumb,
				ui.text {
					entry.name,
					size = "small",
					truncate = true,
					tone = tile_tone,
					weight = tile_weight,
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
