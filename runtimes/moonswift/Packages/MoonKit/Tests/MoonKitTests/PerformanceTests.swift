import Foundation
import Testing

@testable import MoonKit

/// Verifies the runtime optimizations: bounded LRU part caching, scroll/off-screen
/// render deferral with coalescing, selective context re-rendering, and lazy
/// component resolution.
@Suite("Performance runtime")
struct PerformanceTests {
    @Test func partCacheEvictsOldestEntriesBeyondCapacity() throws {
        let app = try Sandbox(["main.luau": """
        local calls = 0
        return mod {
            view = function()
                return ui.list {
                    count = 500,
                    row = function(i)
                        calls += 1
                        return ui.text { "Row " .. i .. " #" .. calls }
                    end,
                }
            end,
        }
        """])
        let workspace = app.workspace()
        workspace.reload()
        #expect(workspace.problems.isEmpty)

        // Ask for 200 distinct rows (more than PartCache.capacity = 128).
        let first = workspace.part(1, key: .number(1), of: "shell")
        #expect(first.text == "Row 1 #1")
        for i in 2...200 {
            _ = workspace.part(1, key: .number(Double(i)), of: "shell")
        }
        // Row 200 is still hot in cache (same call number, no extra Luau invocation).
        let recent = workspace.part(1, key: .number(200), of: "shell")
        #expect(recent.text == "Row 200 #200")
        // Row 1 was evicted by LRU, so asking for it again calls Luau (calls == 201).
        let evicted = workspace.part(1, key: .number(1), of: "shell")
        #expect(evicted.text == "Row 1 #201")
    }

    private final class TickProvider: Provider {
        let name = "ticks"
        var link: ProviderLink?

        func start(_ link: ProviderLink) {
            self.link = link
            link.publish(.fields(["n": .number(0)]))
        }
    }

    @Test func deferralCoalescesProviderPublishesUntilEnded() throws {
        let app = try Sandbox(["main.luau": """
        return mod {
            init = function() return { clicks = 0 } end,
            update = function(state, msg)
                if msg == "click" then state.clicks += 1 end
            end,
            view = function(state, app)
                local n = app.ticks and app.ticks.n or -1
                return ui.text { "n=" .. n .. " c=" .. state.clicks }
            end,
        }
        """])
        let workspace = app.workspace()
        let provider = TickProvider()
        workspace.attach(provider)
        workspace.reload()

        #expect(workspace.drawing(of: "shell").tree?.text == "n=0 c=0")
        let genBefore = workspace.drawing(of: "shell").generation

        workspace.beginDeferring(mod: "shell")
        for i in 1...10 {
            provider.link?.publish(.fields(["n": .number(Double(i))]))
        }
        // Zero re-renders while deferred!
        #expect(workspace.drawing(of: "shell").generation == genBefore)
        #expect(workspace.drawing(of: "shell").tree?.text == "n=0 c=0")

        // Explicit user action still renders immediately even while deferred.
        workspace.send(.string("click"), to: "shell")
        #expect(workspace.drawing(of: "shell").tree?.text == "n=10 c=1")
        let genAfterClick = workspace.drawing(of: "shell").generation

        // More background publishes while still deferred do not re-render.
        for i in 11...20 {
            provider.link?.publish(.fields(["n": .number(Double(i))]))
        }
        #expect(workspace.drawing(of: "shell").generation == genAfterClick)

        // Ending deferral flushes in one coalesced render with the latest value.
        workspace.endDeferring(mod: "shell")
        #expect(workspace.drawing(of: "shell").generation == genAfterClick + 1)
        #expect(workspace.drawing(of: "shell").tree?.text == "n=20 c=1")
    }

    @Test func contextChangesOnlyRedrawModsThatReadThoseKeys() throws {
        let app = try Sandbox([
            "main.luau": """
            return mod {
                view = function() return ui.column { ui.text { "static" }, ui.region { "r" } } end,
            }
            """,
            "mods/watcher/main.luau": """
            return mod {
                region = "r",
                view = function(_, app) return ui.text { tostring(app.window.width) } end,
            }
            """,
        ])
        let workspace = app.workspace()
        workspace.reload()

        let shellGen = workspace.drawing(of: "shell").generation
        let watcherGen = workspace.drawing(of: "watcher").generation

        var next = workspace.context
        next.width = 402
        next.height = 874
        workspace.context = next

        #expect(workspace.drawing(of: "shell").generation == shellGen, "mod not reading app.window skips redraw")
        #expect(workspace.drawing(of: "watcher").generation == watcherGen + 1)
        #expect(workspace.drawing(of: "watcher").tree?.text == "402")
    }

    @Test func nestedDeferralAndEqualPublishDeduplication() throws {
        let app = try Sandbox(["main.luau": """
        return mod {
            subscribe = { "provider/ticks" },
            init = function() return { heard = 0, last = 0 } end,
            update = function(state, msg)
                if type(msg) == "table" and msg.topic == "provider/ticks" then
                    state.heard += 1
                    state.last = msg.value.n
                end
            end,
            view = function(state, app)
                local n = app.ticks and app.ticks.n or -1
                return ui.text { "n=" .. n .. " heard=" .. state.heard .. " last=" .. state.last }
            end,
        }
        """])
        let workspace = app.workspace()
        let provider = TickProvider()
        workspace.attach(provider)
        workspace.reload()
        #expect(workspace.problems.isEmpty)

        let gen0 = workspace.drawing(of: "shell").generation
        let initialText = workspace.drawing(of: "shell").tree?.text
        // Publishing an identical value does not re-render.
        provider.link?.publish(.fields(["n": .number(0)]))
        #expect(workspace.drawing(of: "shell").generation == gen0)

        // Nested deferral (e.g. off-screen + scrolling) only flushes when the outer scope ends.
        workspace.beginDeferring(mod: "shell")
        workspace.beginDeferring(mod: "shell")
        for i in 1...5 {
            provider.link?.publish(.fields(["n": .number(Double(i))]))
        }
        #expect(workspace.drawing(of: "shell").generation == gen0)

        workspace.endDeferring(mod: "shell")
        #expect(workspace.drawing(of: "shell").generation == gen0, "still deferred by outer scope")

        workspace.endDeferring(mod: "shell")
        #expect(workspace.drawing(of: "shell").generation == gen0 + 1)
        // Coalesced: topic delivered once with the latest value (n=5).
        let expectedHeard = initialText == "n=0 heard=1 last=0" ? 2 : 1
        #expect(workspace.drawing(of: "shell").tree?.text == "n=5 heard=\(expectedHeard) last=5")
    }
}
