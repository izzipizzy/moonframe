-- One review action updates three keyed rows in the same draw.
local order = { "instant", "default", "fade" }

return mod {
    styles = {
        [".signal"] = { background = "#ff00ff" },
        [".signal:on"] = { background = "#00ff00" },
        [".instant"] = { transition = "none" },
        [".fade"] = { transition = "fade 300ms" },
    },
    init = function()
        return { reviewed = false }
    end,
    update = function(state, msg)
        if msg == "review" then
            state.reviewed = true
        end
    end,
    view = function(state)
        local function item(i, label)
            local policy = order[i]
            return ui.row {
                key = policy,
                height = 64,
                shrink = false,
                class = if policy == "default" then "signal" else "signal " .. policy,
                state = if state.reviewed then "on" else "off",
                msg = if i == 1 then "review" else nil,
                ui.text(label),
            }
        end
        return ui.column {
            gap = "none",
            grow = true,
            item(1, if state.reviewed then "Reviewed" else "Mark reviewed"),
            item(2, if state.reviewed then "Review complete" else "Review pending"),
            item(3, if state.reviewed then "1 of 1" else "0 of 1"),
        }
    end,
}
