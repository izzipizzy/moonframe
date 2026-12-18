local records = use "studio-data"
local options = use "studio-options"
local furniture = use "studio-entry"
local file_line = use "file-line"
local message_line = use "message-line"

type Entry = {
	id: string, title: string, detail: string?, parent: string?, folder: boolean?, depth: number?,
	icon: IconName?, excerpt: string?, person: string?, body: string?,
}
type State = {
	opened: string, app: string, query: string, find: boolean?, cursor: number?, draft: string,
	width: number, open: { [string]: boolean },
}
type Props = { state: State, decision: WidthDecision?, spec: { minimum: number } }

local function activate(entry: Entry): Data
	return if entry.folder then { toggle = entry.id } else { pick = entry.id }
end

local function row(props: Props, entry: Entry, focused: boolean)
	local state = props.state
	local folder, thread = entry.folder, entry.person ~= nil
	local open = folder and state.open[entry.id]
	local selection = if state.cursor
		then ui.selection("keyboard_cursor", focused)
		else ui.selection("selected_item", state.opened == entry.id)
	local depth = if folder then entry.depth or 0 else 0
	local content
	if folder then
		content = ui.row {
			align = "center", gap = "small",
			ui.icon { name = if open then "chevron-down" else "chevron-right", size = "small", tone = "muted" },
			ui.icon { name = if open then "folder-open" else "folder", tone = "accent" },
			ui.text { entry.title, weight = "medium", truncate = true },
		}
	else
		local line = if thread then message_line else file_line
		local label = line {
			title = entry.title, detail = entry.detail, width = state.width,
			decision = props.decision, decisionMinimum = props.spec.minimum,
		}
		content = furniture { entry = entry, label = label, filtered = state.query ~= "" }
	end
	return ui.row {
		class = "live-entry",
		style = { padding = { top = 6, bottom = 6, left = 7 + depth * 13, right = 7 } },
		align = "center",
		selection = selection,
		layout = if folder then nil else props.decision,
		semantic = { action = if folder then "studio.folder" else "studio.select", id = entry.id },
		accessibility_label = if entry.person then entry.person .. " · " .. entry.title else entry.id,
		tooltip = if state.query ~= "" and entry.parent then entry.id else nil,
		msg = activate(entry),
		content,
	}
end

local function reader(state: State, selected: Entry?)
	if not selected then
		return ui.row {
			gap = "small", padding = "normal", border = "top", align = "center",
			ui.icon { name = "mouse-pointer-2", tone = "accent" },
			ui.text { if state.app == "files" then "Click a file to open it" else "Click a thread to open it",
				size = "small", tone = "muted" },
		}
	end
	if not selected.person then
		return ui.column {
			border = "top", padding = "normal", gap = "small",
			ui.text { selected.id, size = "small", weight = "semibold", truncate = true },
			ui.column {
				style = { background = "background", padding = 9, radius = 6 },
				ui.text { selected.excerpt or "", size = "small", style = { font = "mono" }, lines = 6 },
			},
		}
	end
	return ui.column {
		border = "top", padding = "normal", gap = "small",
		ui.text { selected.title, weight = "semibold", truncate = true },
		ui.text { selected.person, tone = "muted", size = "small" },
		ui.text { selected.body or "", size = "small" },
		ui.input {
			id = "draft", value = state.draft, multiline = true, rows = 3,
			placeholder = "Reply to " .. selected.person .. "…",
			change = { draft = true },
		},
		ui.text { if state.draft == "" then "Private draft" else "Draft kept in this session", size = "small", tone = "muted" },
	}
end

local function width_controls(width)
	local function step(delta)
		local nextWidth = math.clamp(width + delta, 180, 420)
		return ui.button {
			icon = if delta > 0 then "plus" else "minus", small = true,
			disabled = width == nextWidth, variant = "ghost",
			tooltip = "Set pane to " .. nextWidth .. " pt",
			msg = { width = nextWidth },
			semantic = { action = "studio.resize", id = if delta > 0 then "wider" else "narrower" },
		}
	end
	return ui.column {
		style = { gap = 4, padding = { 8, 10 } }, border = "top",
		ui.row {
			gap = "small", align = "center",
			ui.text { "Width", size = "small", tone = "muted" }, ui.spacer(),
			step(-1), ui.text { width .. " pt", weight = "medium", size = "small" }, step(1),
		},
		ui.row {
			options {
				grow = true, label = "Pane width", field = "width", value = width,
				choices = { { 180 }, { 239 }, { 240 }, { 320 } },
			},
		},
	}
end

local function workspace(props: Props, rows: { Entry }, opened: Entry?)
	local state = props.state
	local files = state.app == "files"
	local cursor = math.min(state.cursor or 0, #rows)
	local current = rows[cursor]
	local children: { Element } = {}
	for index, entry in rows do
		table.insert(children, row(props, entry, index == cursor))
	end
	if #rows == 0 then
		table.insert(children, ui.text { "No matches", size = "small", tone = "muted" })
	end
	return ui.column {
		width = state.width, shrink = false, gap = "none", surface = "sidebar", border = "right",
		ui.column {
			style = { gap = 9, padding = { 12, 10, 7, 10 } },
			ui.row {
				align = "center", gap = "small",
				ui.icon { name = if files then "folder-tree" else "inbox", tone = "accent" },
				ui.text { if files then "Trailhead" else "Inbox", weight = "semibold" },
				ui.spacer(), ui.text { tostring(#rows), tone = "muted", size = "small" },
			},
			ui.input {
				id = "filter", focus = state.find, value = state.query,
				placeholder = if files then "Filter files…" else "Filter threads…",
				change = { query = true },
				keys = {
					escape = { query = true, value = "" },
					up = { cursor = math.max(cursor - 1, 1) },
					down = { cursor = math.min(cursor + 1, #rows) },
				},
				submit = if current then activate(current) elseif state.query ~= "" and rows[1] then activate(rows[1]) else nil,
			},
		},
		ui.column {
			scroll = true, grow = true, scroll_to = if current then cursor else nil,
			style = { gap = 1, padding = { 3, 6 } }, table.unpack(children),
		},
		reader(state, opened),
		width_controls(state.width),
	}
end

return component {
	example = {
		state = { app = "files", opened = "main.rs", width = 239, query = "", open = { docs = true } },
		spec = { minimum = 240 },
	},
	title = "Live workspace",
	styles = {
		[".live-entry"] = { radius = 6 },
		[".live-entry:hover"] = { background = "list-hover" },
		[".live-entry:selected"] = { background = "list-active" },
	},
	build = function(props: Props)
		return records {
			state = props.state, visible = true,
			render = function(rows, _, opened)
				return workspace(props, rows, opened)
			end,
		}
	end,
}
