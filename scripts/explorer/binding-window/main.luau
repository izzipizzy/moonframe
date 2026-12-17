return mod {
    init = function()
        return { count = 0, last = "none", bound = "old", disabled = false, revision = 0 }
    end,
    update = function(state, msg)
        if msg == "old" or msg == "new" then
            state.count += 1
            state.last = msg
        elseif msg == "disable" or msg == "enable" or msg == "redraw" then
            state.disabled = msg == "disable"
            state.bound = if msg == "redraw" then "new" else "old"
            state.revision += 1
        end
    end,
    view = function(state)
        return ui.column {
            ui.row { class = "holder", width = 180, height = 44,
                ui.button { "Target", msg = state.bound, disabled = state.disabled,
                    style = { width = 180, height = 44 } },
            },
            ui.button {
                "Count " .. state.count .. " Last " .. state.last .. " Bound "
                    .. state.bound .. " Draw " .. state.revision,
                msg = "status",
            },
        }
    end,
}
