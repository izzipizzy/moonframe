-- Both modules use the same update and view. Each owns its own counter.
local destination = "OTHER"
local colors = { "pink", "red", "green", "blue", "yellow", "cyan" }

return mod {
    styles = {
        [".pink"] = { background = "#ff00ff" },
        [".red"] = { background = "#ff0000" },
        [".green"] = { background = "#00ff00" },
        [".blue"] = { background = "#0000ff" },
        [".yellow"] = { background = "#ffff00" },
        [".cyan"] = { background = "#00ffff" },
    },
    title = "TITLE",
    window = { size = { width = WIDTH, height = 500 } },
    init = function()
        return { n = 0, selected = "0" }
    end,
    update = function(state, msg)
        if msg == "open" then
            return state, { { to = "app:window", msg = { open = "inbox" } } }
        elseif msg == "close" then
            return state, { { to = "app:window", msg = { close = "inbox" } } }
        elseif msg == "next" then
            state.n += 1
            return state, { { to = destination, msg = { n = state.n } } }
        elseif msg == "job" then
            return state, { { to = "provider:echo", msg = { n = state.n } } }
        elseif type(msg) == "table" and msg.n then
            state.n = msg.n
        end
        return state
    end,
    view = function(state, app)
        local delta = if app.echo then app.echo.add or 0 else 0
        local color = colors[1 + (state.n + delta) % #colors]
        local function lane(msg)
            return ui.column { grow = true, shrink = false, msg = msg, class = color }
        end
        return ui.row { grow = true, gap = "none", align = "stretch",
            class = color, lane("open"), lane("next"), lane("job"), lane("close") }
    end,
}
