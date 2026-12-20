return mod {
    init = function()
        return { text = "" }
    end,
    update = function(state, msg)
        if msg == "forbidden" then
            return state, { { to = "provider:gate", msg = "forbidden" } }
        elseif type(msg) == "table" and msg.msg == "edit" then
            state.text = msg.value
            local result = if msg.value == "a" then "ascii"
                elseif msg.value == "aé" then "accent" else "other"
            return state, { { to = "provider:gate", msg = result } }
        end
    end,
    view = function(state)
        return ui.column {
            grow = true,
            ui.input { id = "edit", value = state.text, change = "edit", focus = true },
            ui.button { "Blocked sample", disabled = true, msg = "forbidden" },
        }
    end,
}
