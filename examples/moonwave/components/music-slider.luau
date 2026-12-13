type Props = { width: number, value: number, limit: number, change: any, color: string }

return component {
	title = "Music slider",
	category = "Controls",
	icon = "volume-2",
	description = "Draggable seek or volume control.",
	when = "Adjust a continuous value during playback.",
	props = { width = "Track width", value = "Current value", limit = "Maximum", change = "Pointer message", color = "Track color" },
	example = { width = 140, value = 50, limit = 100, change = { loudness = true }, color = "#67e69a" },
	build = function(p: Props)
		local width, value, limit, change, color = p.width, p.value, p.limit, p.change, p.color
		local fill = width * math.clamp(value / math.max(limit, 1), 0, 1)
		return ui.row {
			width = width, height = 20, pointer = change, cursor = "pointer",
			range = { min = 0, max = math.max(limit, 1), value = value },
			ui.row {
				width = width, height = 4, float = { top = 8, left = 0 },
				style = { radius = 2, background = "foreground/18" },
				ui.row { width = fill, height = 4, style = { background = color, radius = 2 } },
			},
			ui.row { width = 11, height = 11, float = { left = fill - 5, top = 4 }, style = { background = "foreground", radius = 6 } },
		}
	end,
}
