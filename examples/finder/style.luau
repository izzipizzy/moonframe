-- Finder's look: clean macOS light and dark surfaces, translucent sidebar tint,
-- crisp 1px hairlines, and a macOS blue accent.
return style {
	font_size = 13,
	radius = 7,

	colors = {
		background = { light = "#ffffff", dark = "#1e1e20" },
		foreground = { light = "#1d1d1f", dark = "#f2f2f7" },
		sidebar = { light = "#f3f4f6", dark = "#242427" },
		muted = { light = "#f7f7f9", dark = "#262629" },
		border = { light = "#e2e3e7", dark = "#343438" },
		["muted-foreground"] = { light = "#6e6e73", dark = "#98989d" },
		accent = { light = "#0a84ff", dark = "#3b9eff" },
		["list-hover"] = { light = "#00000008", dark = "#ffffff0a" },
		["list-active"] = { light = "#0a84ff1f", dark = "#3b9eff2e" },
	},

	rules = {
		pane = { transition = "slide-fade fast ease-out" },
		["input-caret"] = { background = "accent" },
		["input-selection"] = { background = "accent/22" },
		["input-placeholder"] = { color = "muted-foreground" },
	},
}
