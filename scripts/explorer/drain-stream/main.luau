local topics = { "render", "layout", "paint", "input", "search" }

return mod {
    styles = {
        [".boot"] = { background = "#222222" },
        [".marker"] = { background = "#ff00ff" },
        [".busy"] = { background = "#2244cc" },
        [".done"] = { background = "#00ff00" },
    },
    init = function() return { lanes = "" } end,
    update = function(state, msg)
        state.lanes ..= string.char(64 + msg.lane)
        return state, { {
            to = "provider:searcher",
            msg = {
                ticket = msg.ticket,
                seq = #state.lanes,
                lane = msg.lane,
                query = topics[(msg.lane - 1) % #topics + 1],
            },
        } }
    end,
    view = function(state, app)
        local job = app.searcher
        if not job or not job.ticket then
            return ui.column { grow = true, class = "boot" }
        end
        local complete = job.lanes == state.lanes and #state.lanes == 16 and job.count == 65536
        local lanes = {}
        for i = 1, 16 do
            table.insert(lanes, ui.column {
                width = 28, shrink = false, self_align = "stretch",
                msg = { ticket = job.ticket, lane = i },
            })
        end
        return ui.row {
            grow = true, align = "stretch", justify = "center", gap = "none",
            class = if complete then "done" elseif job.lanes then "busy" else "marker",
            table.unpack(lanes),
        }
    end,
}
