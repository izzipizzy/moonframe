return mod {
	styles = {
		[".inbox"] = { padding = 16, gap = 12 },
		[".inbox-title"] = { size = "title", weight = "bold" },
	},
	view = function()
		return ui.column {
			grow = true,
			class = "inbox",
			ui.row {
				align = "center",
				ui.text { "Inbox", class = "inbox-title" },
				ui.spacer(),
				ui.button { "Pick conversation", command = "inspect", icon = "inspector", variant = "primary" },
			},
			ui.mount "inbox",
		}
	end,
}
