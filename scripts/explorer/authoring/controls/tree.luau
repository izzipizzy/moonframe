local tree = use "tree"
type State = { selected: string, expanded: boolean, reversed: boolean, opened: string, opens: number }
local target = { action = "tree.open", id = "detail" }

local function available(_s: State): (boolean, "available" | "unavailable")
	return true, "available"
end

return mod<<State>> {
	init = function(previous)
		return previous or { selected = "left", expanded = true, reversed = false, opened = "", opens = 0 }
	end,
	update = function(s, msg)
		if msg.select then
			s.selected = msg.select
		elseif msg.fold == "root" then
			s.expanded = not s.expanded
			s.selected = "root"
		elseif msg.reverse then
			s.reversed = not s.reversed
			s.selected = "left"
		elseif msg.action == target.action and msg.id == target.id then
			s.opened = s.selected
			s.opens += 1
		end
	end,
	view = function(s)
		local button = ui.action(target.action, target.id, ui.button { "Open", disabled = not available(s) })
		local children = { { id = "left", label = "Readme" }, { id = "right", label = "Readme" } }
		if s.reversed then
			children[1], children[2] = children[2], children[1]
		end
		return ui.column {
			button,
			tree { selected = s.selected, nodes = {
				{ id = "root", label = "Folder", expanded = s.expanded, children = children },
			} },
		}
	end,
}
