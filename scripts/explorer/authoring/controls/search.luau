local search = use "search-field"
type State = { query: string, result: string, generation: number, open: boolean, dismissals: number }
local target = { action = "search.cancel", id = "find" }

local function available(_s: State): (boolean, "available" | "unavailable")
	return true, "available"
end

return mod<<State>> {
	init = function(previous)
		return previous or { query = "", result = "", generation = 0, open = true, dismissals = 0 }
	end,
	update = function(s, msg)
		if msg.change then
			s.query = msg.value
			s.generation += 1
		elseif msg.reply then
			s.result = msg.reply
		elseif msg.action == target.action and msg.id == target.id then
			s.open = false
			s.dismissals += 1
		end
	end,
	view = function(s)
		local button = ui.action(target.action, target.id, ui.button { "Cancel", disabled = not available(s) })
		return ui.column {
			button,
			s.open and search { id = "find", value = s.query, change = { change = true }, cancel = target, focus = true },
			ui.text { s.result },
		}
	end,
}
