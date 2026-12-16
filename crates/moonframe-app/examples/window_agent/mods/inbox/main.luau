local conversations = use "conversation-list"

local rows = {
	{ id = "1", name = "Sofia Reyes", preview = "The new icons are ready for review.", time = "10:42", online = true, unread = 2 },
	{ id = "2", name = "Kai Chen", preview = "Can we move our call to 2?", time = "10:36", draft = true },
	{ id = "3", name = "Nora Bell", preview = "Meet you by the east entrance.", time = "10:18", online = true, mine = true },
	{ id = "4", name = "Amir Hassan", preview = "Sent over the first set of photos.", time = "09:55", unread = 3 },
	{ id = "5", name = "June Park", preview = "The train gets in at 6:30.", time = "09:12" },
	{ id = "6", name = "Mateo Silva", preview = "Thanks for the book recommendation!", time = "Yesterday", online = true },
	{ id = "7", name = "Ari Patel", preview = "I booked the studio.", time = "Yesterday", mine = true },
	{ id = "8", name = "Ruth Lewis", preview = "We can try another palette.", time = "Monday" },
	{ id = "9", name = "Maya Diaz", preview = "Lunch on Friday?", time = "Monday" },
	{ id = "10", name = "Sam Ito", preview = "Saved a seat for you.", time = "Sunday" },
}

type State = { selected: string? }

return mod<<State>> {
	init = function(previous)
		return previous or {}
	end,
	update = function(state, msg)
		if type(msg) == "table" and msg.select then
			state.selected = msg.select
		end
	end,
	view = function(state)
		return ui.column {
			grow = true,
			gap = "small",
			ui.text { "Pick a row to inspect the inbox. Names and messages stay private.", tone = "muted" },
			conversations {
				list_id = "threads",
				action = "inbox.open",
				conversations = rows,
				selected = state.selected,
			},
		}
	end,
}
