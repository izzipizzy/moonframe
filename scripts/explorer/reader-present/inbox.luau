local conversations = use "conversation-list"
local rows = {}
for i = 1, 96 do
    rows[i] = {
        id = tostring(i), name = "Pane " .. i, preview = "Review",
        draft = i == 2, time = "11:25", online = i % 3 == 0, unread = i % 4,
    }
end

local function marker(n, selected)
    local bits = { height = 64, shrink = false, gap = "none" }
    local function cell(color)
        table.insert(bits, ui.column { grow = true, height = 64, class = color })
    end
    cell("guard-start")
    for polarity = 0, 1 do
        for index = 0, 4 do
            local bit = if index == 0 then tonumber(selected) - 1 else math.floor(n / (2 ^ index)) % 2
            cell(if bit == polarity then "zero" else "one")
        end
    end
    cell("guard-end")
    return ui.row(bits)
end

return mod {
    subscribe = { "provider/pulse" },
    styles = {
        [".guard-start"] = { background = "#0000ff", transition = "none" },
        [".guard-end"] = { background = "#ff0000", transition = "none" },
        [".zero"] = { background = "#ff00ff", transition = "none" },
        [".one"] = { background = "#00ff00", transition = "none" },
    },
    init = function()
        return { selected = "1", step = 0 }
    end,
    update = function(state, msg)
        if type(msg) == "table" and msg.topic == "provider/pulse" and type(msg.value) == "table" then
            local nextStep = msg.value.step
            if nextStep == state.step + 1 and nextStep <= 11 then
                state.step = nextStep
                state.selected = if state.selected == "1" then "2" else "1"
            end
        end
    end,
    view = function(state)
        return ui.column {
            grow = true,
            gap = "none",
            marker(state.step, state.selected),
            ui.column {
                grow = true, scroll = true,
                conversations { conversations = rows, selected = state.selected, action = "inbox.open" },
            },
        }
    end,
}
