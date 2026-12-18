local conversations = use "conversation-list"
local topic = "TOPIC"

return mod {
	init = function(previous)
		return previous or {}
	end,
	update = function(state, msg)
		return { selected = msg.select }, {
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
