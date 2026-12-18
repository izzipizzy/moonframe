-- The mount owns the breakpoint. Only the shell needs the exact width.
local function showSizes(kinds: { TabKind }, width: number): boolean?
	for _, kind in kinds do
		if kind.kind == "mod:explorer" then
			local minimum = kind.props and kind.props.sizeMinWidth
			if type(minimum) == "number" then
				return width >= minimum
			end
		end
	end
	return nil
end

return mod {
	init = function(previous) return previous or 241 end,
	update = function(_, width) return width end,
	view = function(width, app)
		return ui.row {
			grow = true,
			gap = "none",
			ui.column {
				class = "pane",
				width = width,
				shrink = false,
				ui.mount {
					"explorer",
					id = "files",
					props = { framed = true, id = "files", showSizes = showSizes(app.kinds, width) },
				},
			},
			ui.column { width = 320, ui.mount "explorer" },
		}
	end,
}
