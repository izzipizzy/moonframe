-- The same command, descendant and local message on both renderers.
return mod {
	subscribe = { "app/inspect" },
	init = function()
		return { draft = "synthetic private text", result = "idle", opened = 0, revision = 0 }
	end,
	update = function(state, msg)
		if msg == "redraw" then
			state.revision += 1
		elseif type(msg) == "table" and msg.topic == "app/inspect" then
			local answer = msg.value
			state.answer = answer
			if answer.picking then
				state.result = "armed"
			elseif answer.picked then
				state.result = answer.target.action .. "/" .. answer.target.id
			else
				state.result = "miss"
			end
		else
			state.opened += 1
		end
	end,
	view = function(state)
		local function entry(label, id, public)
			return ui.row {
				semantic = { action = "studio.select", id = id },
				layout = ui.width_decision { feature = "detail", public = public, prop = 239, minimum = 240 },
				msg = { open = id },
				ui.column { class = label, ui.text(label) },
			}
		end
		return ui.column {
			grow = true,
			ui.row { class = "arm", command = "inspect-layout", ui.text("arm") },
			entry("descendant", "second", true),
			entry("private", "private", false),
			entry("duplicate", "repeat", true),
			entry("other", "repeat", true),
			ui.text("log:" .. state.result .. "/" .. state.opened .. "/" .. state.revision),
		}
	end,
}
