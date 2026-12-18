local conversations = use "conversation-list"
local rows = {}
for i = 1, 96 do
    rows[i] = {
        id = tostring(i), name = "Pane " .. i, preview = "Review",
        draft = i == 2, time = "11:25", online = i % 3 == 0, unread = i % 4,
    }
end

return mod {
    styles = {
        [".first"] = { background = "#ff00ff", transition = "none" },
        [".second"] = { background = "#00ff00", transition = "none" },
    },
    init = function()
        return { selected = "1" }
    end,
    update = function(state, msg)
        if msg == "switch" then
            state.selected = if state.selected == "1" then "2" else "1"
        end
    end,
    view = function(state)
        return ui.column {
            grow = true,
            gap = "none",
            ui.row {
                height = 64, shrink = false, msg = "switch",
                class = if state.selected == "1" then "first" else "second",
                ui.text("Switch conversation"),
            },
            ui.column {
                grow = true, scroll = true,
                conversations { conversations = rows, selected = state.selected, action = "inbox.open" },
            },
        }
    end,
}
