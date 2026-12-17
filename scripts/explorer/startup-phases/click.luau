return mod {
    styles = {
        [".marker"] = { background = "#ff00ff" },
        [".changed"] = { background = "#00ff00" },
    },
    init = function() return { changed = false } end,
    update = function(state, msg)
        if msg == "change" then state.changed = true end
    end,
    view = function(state)
        return ui.column {
            grow = true,
            class = if state.changed then "changed" else "marker",
            msg = "change",
        }
    end,
}
