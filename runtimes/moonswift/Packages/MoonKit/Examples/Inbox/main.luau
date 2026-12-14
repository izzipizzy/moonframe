local function row(unread, sender, subject)
	return ui.row {
		key = if unread then "new" else "seen",
		ui.icon { if unread then "envelope" else "envelope.open" },
		ui.column {
			ui.text { sender, style = { weight = if unread then "bold" else "regular" } },
			ui.text { "Re: " .. subject },
		},
	}
end

return mod {
	view = function()
		return ui.list {
			row(false, "{sender}", "{subject}"),
			row(true, "{sender}", "{subject}"),
		}
	end,
}
