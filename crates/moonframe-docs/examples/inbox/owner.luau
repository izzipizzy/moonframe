local conversations = use "conversation-list"
local topic = "TOPIC"

return mod {
	init = function()
		return {}
	end,
	update = function(state, msg)
		if msg.focus then
			return { selected = state.selected, focus = msg.focus }
		end
		return { selected = msg.select, focus = state.focus }, {
			{ to = "provider:" .. topic, msg = { open = msg.select } },
		}
	end,
	view = function(state, app)
		return conversations {
			list_id = "threads",
			conversations = app[topic] or {},
			action = "inbox.open",
			selected = state.selected,
		}
	end,
}
