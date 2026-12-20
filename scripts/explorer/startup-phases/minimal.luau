return mod {
    styles = { [".marker"] = { background = "#ff00ff" } },
    view = function() return ui.column { grow = true, class = "marker" } end,
}
