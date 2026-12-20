local function can_sync(online)
    return online, if online then "available" else "unavailable"
end
local sync = ui.declare_action {
    action = "sync", id = "project", effects = {},
    guard_input = "online", available = can_sync,
}
return mod {
    init = function() return { online = false, received = 0 } end,
    update = function(state, msg)
        if msg == "connect" then
            state.online = true
        elseif sync.matches(msg) and sync.available(state.online) then
            state.received += 1
        else
            state.received += 100
        end
    end,
    view = function(state)
        return ui.column {
            ui.button { "Synchronize", msg = "other" },
            ui.row {
                width = 82, height = 32, style = { clip = true },
                sync.button(state.online, ui.button { "Synchronize", style = { width = 160 } }),
            },
            ui.text("Received " .. state.received),
        }
    end,
}
