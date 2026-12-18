-- A fixed column owns its allocation. Give the mount that same width in
-- the same view, without changing its identity on every resize.
return mod {
	init = function(previous) return previous or 241 end,
	update = function(_, width) return width end,
	view = function(width)
		return ui.row {
			grow = true,
			gap = "none",
			ui.column {
				class = "pane",
				width = width,
				shrink = false,
				ui.mount { "explorer", id = "files", props = { framed = true, id = "files", paneWidth = width } },
			},
			ui.column { width = 320, ui.mount "explorer" },
		}
	end,
}
