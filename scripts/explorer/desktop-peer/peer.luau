return mod {
    title = "Provider peer",
    window = { size = { width = 320, height = 240 } },
    styles = {
        [".waiting"] = { background = "#0000ff" },
        [".done"] = { background = "#ffff00" },
    },
    subscribe = { "provider/gate" },
    init = function()
        return { phase = "initial" }
    end,
    update = function(state, msg)
        if msg.topic ~= "provider/gate" then return end
        local phase = msg.value and msg.value.phase
        if phase == "ready" and state.phase == "initial" then
            state.phase = "waiting"
            return state, {
                { to = "app:window", msg = "peer" },
                { to = "provider:gate", msg = "work" },
            }
        elseif phase == "complete" and state.phase == "waiting" then
            state.phase = "done"
            return state, { { to = "provider:gate", msg = "ack" } }
        end
    end,
    view = function(state)
        return ui.column { grow = true, class = state.phase, ui.text(state.phase) }
    end,
}
