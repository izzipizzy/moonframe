local grid = use "table"
type State = { sort: string, descending: boolean, checked: { [string]: boolean }, reversed: boolean }
local target = { action = "grid.sort", id = "size" }

local function available(_s: State): (boolean, "available" | "unavailable")
	return true, "available"
end

return mod<<State>> {
	init = function(previous)
		return previous or { sort = "name", descending = false, checked = {}, reversed = false }
	end,
	update = function(s, msg)
		if msg.check then
			s.checked[msg.check] = not s.checked[msg.check]
		elseif msg.regroup then
			s.reversed = not s.reversed
			s.checked = {}
		elseif msg.action == target.action and msg.id == target.id then
			s.sort = "size"
		elseif msg.sort then
			s.descending = s.sort == msg.sort and not s.descending
			s.sort = msg.sort
		end
	end,
	view = function(s)
		local button = ui.action(target.action, target.id, ui.button { "Sort by size", disabled = not available(s) })
		local groups = {
			{ id = "a", title = "Team A", rows = { { id = "one", name = "Notes", size = "5" } } },
			{ id = "b", title = "Team B", rows = { { id = "two", name = "Notes", size = "9" } } },
		}
		if s.reversed then
			groups[1], groups[2] = groups[2], groups[1]
		end
		return ui.column {
			button,
			grid {
				columns = { { key = "name", title = "Name" }, { key = "size", title = "Size" } },
				groups = groups, sort = s.sort, descending = s.descending, checkable = true, checks = s.checked,
			},
		}
	end,
}
