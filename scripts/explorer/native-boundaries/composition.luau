return mod {
    init = function() return { text = "", log = "log:" } end,
    update = function(state, msg)
        if type(msg) == "table" and (msg.msg == "edit" or msg.msg == "submit") then
            if msg.msg == "edit" then state.text = msg.value end
            state.log ..= "|" .. msg.msg .. "=" .. msg.value
        end
    end,
    view = function(state)
        return ui.column {
            grow = true,
            ui.input { id = "edit", value = state.text, change = "edit", submit = "submit", focus = true },
            ui.text(state.log),
        }
    end,
}
