return mod {
    init = function()
        return { count = 0, disabled = false, revision = 0 }
    end,
    update = function(state, msg)
        if msg == "fire" then
            state.count += 1
        elseif msg == "disable" or msg == "enable" or msg == "redraw" then
            state.disabled = msg == "disable"
            state.revision += 1
        end
    end,
    view = function(state)
        return ui.column {
            ui.row { class = "holder", width = 180, height = 44,
                ui.button { "Target", msg = "fire", disabled = state.disabled,
                    style = { width = 180, height = 44 } },
            },
            ui.button { "Count " .. state.count .. " Draw " .. state.revision, msg = "status" },
        }
    end,
}
