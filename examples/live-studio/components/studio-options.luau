-- Keep each segment addressable at the native action boundary.
type Value = number | string
type Props = {
	label: string, field: string, value: Value, grow: boolean?,
	change: ((Value) -> Data)?, choices: { { Value } },
}

return component {
	example = { field = "width", label = "Width", value = 239, choices = { { 239 }, { 240 } } },
	title = "Studio options",
	styles = {
		[".studio-track"] = { background = "muted", padding = 2, radius = 8, gap = 1 },
		[".studio-choice"] = { padding = { 3, 7 }, radius = 6, gap = 4, color = "muted-foreground" },
		[".studio-choice:hover"] = { background = "list-hover", color = "foreground" },
		[".studio-choice:selected"] = { background = "background", color = "foreground", shadow = "0 1 2 #00000020" },
	},
	build = function(props: Props)
		local cells: { Element } = {}
		for _, choice in props.choices do
			local value, name = choice[1], tostring(choice[2] or choice[1])
			local chosen = value == props.value
			table.insert(cells, ui.row {
				class = "studio-choice",
				align = "center",
				justify = "center",
				grow = props.grow,
				selected = chosen,
				msg = if props.change then props.change(value) else { [props.field] = value },
				semantic = { action = "studio." .. props.field, id = tostring(value) },
				accessibility_label = props.label .. " · " .. name,
				tooltip = if choice[3] then tostring(choice[3]) else nil,
				ui.text { name, size = "small", weight = if chosen then "semibold" else "normal" },
			})
		end
		return ui.row { class = "studio-track", wrap = true, align = "center", grow = props.grow, table.unpack(cells) }
	end,
}
