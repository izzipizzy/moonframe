return mod {
	window = { titlebar = "hidden", traffic_lights = { x = 18, y = 20 }, size = { width = 1180, height = 840 } },

	view = function()
		return ui.column {
			grow = true,
			ui.region "main",
			ui.row { float = { at = "bottom-right", inset = 18 }, ui.mount "feedback" },
		}
	end,
}
