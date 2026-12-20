return mod {
    styles = {
        [".boot"] = { background = "#222222" },
        [".marker"] = { background = "#ff00ff" },
        [".changed"] = { background = "#00ff00" },
    },
    init = function() return {} end,
    update = function(state, msg)
        state.ticket = msg.ticket
        return state, { { to = "provider:searcher", msg = { query = "render", ticket = msg.ticket } } }
    end,
    view = function(state, app)
        local job = app.searcher
        if not job or not job.ticket then
            return ui.column { grow = true, class = "boot" }
        end
        local done = job.phase == "done" and job.ticket == state.ticket and job.count == 16384
            and job.ids[1] == 4745 and job.ids[10] == 50150
        return ui.column {
            grow = true,
            class = if done then "changed" else "marker",
            msg = { ticket = job.ticket },
        }
    end,
}
