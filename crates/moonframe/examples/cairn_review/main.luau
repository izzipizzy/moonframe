-- Only the shipped palette is mounted. Decisions belong to the launching terminal.
return mod {
	window = { size = { width = 940, height = 680 } },
	menus = {
		{ title = "View", items = {
			{ label = "Command Palette", msg = "open", to = "palette", shortcut = "secondary-shift-p" },
		} },
	},
	styles = {
		[".instructions"] = { padding = 32, gap = 18, background = "card", radius = 12, border = true },
		[".heading"] = { size = "title", weight = "semibold" },
		[".eyebrow"] = { color = "link", weight = "semibold", size = "small" },
	},
	view = function(_, app)
		local shortcut = if app.window.platform == "macos" then "⌘⇧P" else "Ctrl+Shift+P"
		return ui.column { grow = true, gap = "none",
			ui.column { grow = true, align = "center", justify = "center",
				ui.column { class = "instructions",
					ui.text { "CAIRN   /   DISPOSABLE COPY", class = "eyebrow" },
					ui.text { "Review the empty result message", class = "heading" },
					ui.text { `1    Open Commands ({shortcut}) and type zzq to see an empty result.` },
					ui.text { "2    In the launch terminal, enter preview to see the proposed change." },
					ui.text { "3    Enter approve ID or decline ID with the number shown." },
					ui.text { "4    After reload, enter status. Use undo to review the reverse edit." },
					ui.text { "Only the palette is active. Closing this demo discards the copy.", tone = "muted" },
				},
			},
			ui.mount "palette",
		}
	end,
}
