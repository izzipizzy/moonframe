local dialog = use "dialog"
type State = { open: boolean, busy: boolean, restored: boolean, dismissals: number }
local target = { action = "dialog.dismiss", id = "rename" }

local function available(_s: State): (boolean, "available" | "unavailable")
	return true, "available"
end

return mod<<State>> {
	init = function(previous)
		return previous or { open = true, busy = false, restored = false, dismissals = 0 }
	end,
	update = function(s, msg)
		if msg.submit then
			s.busy = true
		elseif msg.done ~= nil then
			s.busy = false
		elseif msg.action == target.action and msg.id == target.id then
			s.open = false
			s.dismissals += 1
		end
	end,
	view = function(s)
		local button = ui.action(target.action, target.id, ui.button { "Dismiss", disabled = not available(s) })
		return ui.column {
			ui.input { id = "launcher", focus = s.restored, value = "" },
			dialog {
				title = "Rename", open = s.open, dismiss = target, submit = { submit = true },
				ui.text { if s.busy then "Saving" else "Ready" }, button,
			},
		}
	end,
}
