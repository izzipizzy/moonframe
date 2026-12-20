-- Guest timing fixture. Only the first row carries the screen marker.
return mod {
    styles = {
        [".ready"] = { background = "#ff00ff" },
        [".selected"] = { background = "#00ff00" },
    },
    init = function()
        return { selected = false }
    end,
    update = function(state, msg)
        if msg.select == 1 then
            state.selected = not state.selected
        end
    end,
    view = function(state)
        return ui.list {
            id = "threads",
            grow = true,
            count = 10000,
            row_height = 48,
            row = function(i)
                return ui.row {
                    height = 48,
                    class = if i == 1 then (if state.selected then "selected" else "ready") else nil,
                    semantic = { action = "inbox.open", id = tostring(i) },
                    msg = { select = i },
                    ui.text("Conversation " .. i),
                }
            end,
        }
    end,
}
