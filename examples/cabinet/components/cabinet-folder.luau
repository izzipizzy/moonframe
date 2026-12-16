-- Browser and inspector both resolve artwork relative to mods/<name>/.
return component {
	title = "Cabinet Folder",
	category = "Data",
	icon = "folder",
	description = "Blue folder artwork for directory rows, tiles and previews.",
	when = "A directory appears in Cabinet.",
	props = { width = "Width in points" },
	example = { width = 96 },
	build = function(props: any)
		local width = props.width or 96
		return ui.image {
			src = "../../art/folder.svg",
			width = width,
			height = math.round(width * 0.8),
			fit = "contain",
		}
	end,
}
