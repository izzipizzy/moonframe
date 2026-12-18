local row = use "settings-row"
type State = { managed: boolean, enabled: boolean, writes: number }
local target = { action = "setting.toggle", id = "sync" }

local function available(_s: State): (boolean, "available" | "unavailable")
	return true, "available"
end

return mod<<State>> {
	init = function(previous)
		return previous or { managed = false, enabled = false, writes = 0 }
	end,
	update = function(s, msg)
		if msg.policy ~= nil then
			s.managed = msg.policy
		elseif msg.action == target.action and msg.id == target.id then
			s.enabled = not s.enabled
			s.writes += 1
		end
	end,
	view = function(s)
		local button = ui.action(target.action, target.id, ui.button { "Change", disabled = not available(s) })
		return ui.column {
			keys = { ["secondary-enter"] = target },
			row { title = "Sync", description = if s.enabled then "On" else "Off", button },
		}
	end,
}
