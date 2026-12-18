return mod {
    init = function()
        return { count = 0, locked = false, order = "initial" }
    end,
    update = function(s, message)
        s.count += 1
        if message == "Lock" then
            s.locked = not s.locked
        elseif message == "Move" or message == "Remove" or message == "Reuse" then
            s.order = message
        end
        return s, { { to = "provider:gate", msg = message } }
    end,
    view = function(s)
        local function item(name, disabled)
            return ui.button { name, msg = name, disabled = disabled == true, style = { width = 160, height = 32 } }
        end
        local function named(key, name)
            return ui.row { key = key, height = 32, shrink = false, item(name) }
        end
        local a, b = named("alpha", "Alpha"), named("beta", "Beta")
        local rows = { a, b }
        if s.order == "Move" then
            rows = { b, a }
        elseif s.order == "Remove" then
            rows = { b, named("delta", "Delta") }
        elseif s.order == "Reuse" then
            rows = { b, named("alpha", "Gamma") }
        end
        return ui.column {
            gap = "none",
            ui.row { height = 96, shrink = false, ui.text("Geometry") },
            ui.row { gap = "none",
                ui.row { width = 48, height = 32, style = { clip = true }, item("Target") },
                item("Neighbor"),
            },
            ui.column { class = "feed", height = 48, width = 200, scroll = true, gap = "none",
                item("First", s.locked), item("Second"), item("Third"), item("Fourth"),
            },
            ui.row { gap = "none", item("Lock"), item("Move"), item("Remove"), item("Reuse") },
            ui.column { gap = "none", table.unpack(rows) },
            ui.text("Received " .. s.count),
        }
    end,
}
