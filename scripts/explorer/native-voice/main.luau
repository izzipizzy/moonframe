return mod {
    init = function() return { count = 0 } end,
    update = function(s, message)
        s.count += 1
        return s, { { to = "provider:gate", msg = message } }
    end,
    view = function(s)
        local function item(name)
            return ui.button { name, msg = name, style = { width = 160, height = 32 } }
        end
        return ui.column {
            gap = "none",
            ui.row { height = 96, shrink = false, ui.text("Geometry") },
            ui.row { gap = "none",
                ui.row { width = 48, height = 32, style = { clip = true }, item("Target") },
                item("Neighbor"),
            },
            ui.column { class = "feed", height = 48, width = 200, scroll = true, gap = "none",
                item("First"), item("Second"), item("Third"), item("Fourth"),
            },
            ui.text("Received " .. s.count),
        }
    end,
}
