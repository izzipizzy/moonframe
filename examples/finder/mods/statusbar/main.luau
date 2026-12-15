-- Bottom path bar (clickable breadcrumbs) and status bar (item count,
-- selection size, available disk space).

local breadcrumbs = use "breadcrumbs"
local status_bar = use "status-bar"

type State = {
	selected: any,
}

local function loose(list: { any }): { any }
	return list
end

local function build_crumbs(path: string): { any }
	local crumbs: { any } = {
		{ label = "Macintosh HD", icon = "hard-drive", msg = { go = "/" } },
	}
	if path == "" or path == "/" then
		return crumbs
	end
	local acc = ""
	for part in string.gmatch(path, "[^/]+") do
		acc = acc .. "/" .. part
		local target = acc
		table.insert(crumbs, { label = part, msg = { go = target } })
	end
	return crumbs
end

return mod {
	init = function(): State
		return { selected = nil }
	end,

	update = function(state: State, msg: any)
		if type(msg) == "table" and msg.selected ~= nil then
			state.selected = if msg.selected == false then nil else msg.selected
			return state
		end
	end,

	view = function(state: State, app)
		local fs = app.fs
		local current = fs and fs.path or "/"
		local dir = fs and fs.directories and fs.directories[current]
		local total = dir and dir.total or 0
		local free_label = fs and fs.free_label or ""

		local summary = tostring(total) .. (if total == 1 then " item" else " items")
		if dir and dir.truncated then
			summary = summary .. " (showing first 2,000)"
		end
		if state.selected then
			local sel_size = state.selected.size_label
			if sel_size and sel_size ~= "—" then
				summary = summary .. ", 1 selected (" .. sel_size .. ")"
			else
				summary = summary .. ", 1 selected"
			end
		end

		return ui.column {
			gap = "none",
			ui.divider(),
			ui.row {
				padding = "none",
				align = "center",
				surface = "muted",
				style = { padding = { 4, 12 } },
				breadcrumbs { crumbs = build_crumbs(current), to = "browser" },
			},
			ui.divider(),
			status_bar {
				separators = true,
				left = loose {
					{ text = summary, tone = "muted" },
				},
				right = loose {
					{ text = free_label, tone = "muted", mono = true },
				},
			},
		}
	end,
}
