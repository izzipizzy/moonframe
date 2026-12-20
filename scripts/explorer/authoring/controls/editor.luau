type State = { text: string, saved: string, pending: string?, dirty: boolean, writes: number }
local target = { action = "document.save", id = "doc" }

local function available(s: State): (boolean, "available" | "clean" | "saving")
	if not s.dirty then
		return false, "clean"
	end
	return true, "available"
end

return mod<<State>> {
	init = function(previous)
		return previous or { text = "base", saved = "base", dirty = false, writes = 0 }
	end,
	update = function(s, msg)
		if msg.change then
			s.text = msg.value
			s.dirty = s.text ~= s.saved
		elseif msg.done ~= nil then
			s.saved = s.text
			s.dirty = false
			s.pending = nil
		elseif msg.action == target.action and msg.id == target.id and available(s) then
			s.pending = s.text
			s.writes += 1
		end
	end,
	view = function(s)
		local button = ui.action(target.action, target.id, ui.button { "Save", disabled = not available(s) })
		return ui.column {
			keys = { ["secondary-s"] = target },
			ui.input { id = "doc", multiline = true, value = s.text, change = { change = true } },
			button,
		}
	end,
}
