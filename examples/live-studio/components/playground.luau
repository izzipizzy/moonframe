local records = use "studio-data"
local options = use "studio-options"
local furniture = use "studio-entry"
local file_line = use "file-line"
local message_line = use "message-line"

type Spec = { layout: string, minimum: number, gap: number, tone: string, weight: Weight }
type Label = {
	direction: string, grow: boolean, align: Align, gap: number?,
	children: { { text: string, size: FontSize?, weight: Weight?, tone: Tone?, truncate: boolean, color: string } },
}
type Props = {
	state: { app: string, theme: string, playWidth: number, query: string, edit: Spec? },
	studio: { reverse: boolean?, sample: Label? }, candidate: Spec?,
}
type Record = { title: string, detail: string, person: string? }
type Palette = { [string]: string }
local themes: { [string]: Palette } = {
	dark = { surface = "#1b202b", default = "#edf2fc", muted = "#aab4c6", accent = "#8ebaff" },
	light = { surface = "#f4f6fa", default = "#1a2333", muted = "#55657c", accent = "#1f5dc6" },
}

-- The worker has already evaluated the candidate at this width and theme.
-- Copy only passive presentation fields from its checked label.
local function checkedLabel(label: Label)
	local children: { Element } = {}
	for _, child in label.children do
		table.insert(children, ui.text {
			child.text, size = child.size, weight = child.weight, tone = child.tone,
			truncate = child.truncate, style = { color = child.color },
		})
	end
	local stack: (StackProps) -> Element = if label.direction == "column" then ui.column else ui.row
	return stack {
		grow = label.grow, align = label.align, style = { gap = label.gap },
		table.unpack(children),
	}
end

local function sample(props: Props, record: Record, name: string, checked: Label?)
	local state = props.state
	local width, colors = state.playWidth, themes[state.theme]
	local line = if record.person then message_line else file_line
	local label = if checked then checkedLabel(checked) else line {
		title = record.title, detail = record.detail, width = width, palette = colors,
	}
	return ui.column {
		shrink = false, width = width, gap = "small",
		ui.row {
			align = "center",
			ui.text { name, weight = "medium", size = "small", tone = if checked then "accent" else "normal" },
			ui.spacer(), ui.text { `{width} pt`, tone = "muted", size = "small" },
		},
		ui.row {
			key = if checked then "proposed" else "original",
			align = "center", style = { background = colors.surface, padding = { 12, 13 }, radius = 7, clip = true },
			furniture {
				entry = record, filtered = state.query ~= "", palette = colors,
				label = ui.row {
					key = if checked then nil else "studio-label", grow = true, gap = "none", label,
				},
			},
		},
	}
end

local function playground(props: Props, record: Record?)
	if not record then
		return ui.row {}
	end
	local state = props.state
	local checked = if props.candidate then props.studio.sample else nil
	local name = if props.studio.reverse then "Undo" else "Proposed"
	return ui.column {
		style = { padding = 12, gap = 12, radius = 10 }, border = "all",
		ui.row {
			align = "center", wrap = true, gap = "small",
			ui.icon { name = "columns-2", size = "small" },
			ui.text { "Playground", weight = "semibold" }, ui.spacer(),
			options {
				label = "Sample theme", field = "theme", value = state.theme,
				choices = { { "light", "Light" }, { "dark", "Dark" } },
			},
		},
		ui.row {
			align = "center", wrap = true, gap = "small",
			ui.text { "Sample width", size = "small", tone = "muted" },
			options {
				label = "Sample width", field = "playWidth", value = state.playWidth,
				choices = { { 180 }, { 239 }, { 240 }, { 320 }, { 420 } },
			},
		},
		ui.row {
			scroll = "x", wrap = true, align = "start", gap = "large",
			sample(props, record, "Original", nil),
			if checked then sample(props, record, name, checked) else nil,
		},
		ui.text {
			if checked then "Checked Luau output. Change the sample width or theme to check again."
			elseif state.edit then "This draft is local. Preview to check the generated Luau."
			else "Edit a property or ask for a change to compare layouts.",
			size = "small", tone = "muted",
		},
	}
end

return component {
	example = {
		state = { app = "files", id = "main.rs", query = "", playWidth = 239, theme = "light" },
		studio = {},
	},
	title = "Row playground",
	build = function(props: Props)
		return records {
			state = props.state,
			render = function(_, selected)
				return playground(props, selected)
			end,
		}
	end,
}
