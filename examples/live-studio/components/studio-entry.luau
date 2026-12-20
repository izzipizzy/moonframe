-- Shared row furniture for the interactive pane and the inert samples. The
-- caller owns the click, the selection and the editable label component.
type Props = {
	entry: { depth: number?, icon: IconName?, person: string? },
	label: Child, filtered: boolean, palette: { muted: string, accent: string }?,
}

return component {
	example = { entry = { id = "main.rs", icon = "file-code" }, label = "main.rs", filtered = false },
	title = "Workspace entry",
	build = function(props: Props)
		local entry, colors = props.entry, props.palette
		if entry.person then
			return ui.column {
				grow = true, style = { gap = 2 },
				ui.text {
					entry.person, size = "small", tone = "muted", truncate = true,
					style = if colors then { color = colors.muted } else nil,
				},
				ui.row { props.label },
			}
		end
		local depth = if props.filtered then 0 else entry.depth or 0
		local code = entry.icon == "file-code"
		return ui.row {
			grow = true, gap = "small", align = "center",
			ui.row { width = 12 + depth * 13 },
			ui.icon {
				name = entry.icon, tone = if code then "accent" else "muted",
				style = if colors then { color = if code then colors.accent else colors.muted } else nil,
			},
			props.label,
		}
	end,
}
