local palette = use "command-palette"

type State = { look: string, flipped: boolean, count: number, last: string }

return mod<<State>> {
	init = function(previous)
		return previous or { look = "spotlight", flipped = false, count = 0, last = "" }
	end,
	update = function(state, msg)
		if type(msg) == "table" and msg.look then
			state.look = msg.look
		elseif msg == "flip" then
			state.flipped = not state.flipped
		else
			state.count += 1
			state.last = if type(msg) == "table" then msg.run or "?" else "?"
		end
	end,
	view = function(state)
		local commands: { any } = {
			{ id = "a", action = "demo.choose", label = "Run A", detail = "Ready", disabled_reason = "Ignore me" },
			{ id = "b", action = "demo.choose", label = "Run B", disabled = true, detail = "Local", disabled_reason = if state.flipped then "Needs sync" else "Save first" },
			{ id = "c", label = "Run C", detail = "", disabled = true, disabled_reason = "Hors ligne" },
			{ id = "d", label = "Run D", disabled = true, detail = "Legacy" },
			{ id = "f", label = "Run F", disabled = true, disabled_reason = "", detail = "Fallback" },
			{ id = "e", label = "Open file" },
		}
		if state.flipped then
			commands[1], commands[2] = commands[2], commands[1]
		end
		return palette { id = "demo", open = true, commands = commands, look = state.look }
	end,
}
