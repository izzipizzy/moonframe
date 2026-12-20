return mod {
    init = function()
        return { text = "" }
    end,
    update = function(state, msg)
        local event = nil
        if msg == "blocked" or msg == "allowed" then
            event = msg
        elseif type(msg) == "table" and msg.msg == "edit" then
            state.text = msg.value
            event = { edit = msg.value }
        elseif type(msg) == "table" and msg.msg == "submit" then
            event = { submit = msg.value }
        end
        if event then
            return state, { { to = "provider:gate", msg = event } }
        end
    end,
    view = function(state)
        return ui.column {
            grow = true,
            ui.input { id = "edit", value = state.text, change = "edit", submit = "submit", focus = true },
            ui.button { "Blocked sample", disabled = true, msg = "blocked" },
            ui.button { "Allowed sample", msg = "allowed" },
        }
    end,
}
