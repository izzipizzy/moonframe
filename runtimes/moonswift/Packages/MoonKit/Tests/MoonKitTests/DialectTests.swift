import Testing

@testable import MoonKit

/// Luau written for another host, run through a dialect of two chunks.
@Suite("Dialects")
struct DialectTests {
    private let dialect = Dialect([
        .init(name: "host.luau", source: #"""
            local clock = ...
            local made
            local mod, ui, send = mod, ui, send
            app_api = table.freeze {
                define = function(definition) made = definition end,
                now = clock,
            }
            mod, ui, send = nil, nil, nil
            _G.mod, _G.ui, _G.send = nil, nil, nil
            return function() return made end
            """#),
        .init(name: "draw.luau", source: #"""
            local found = ...
            return function()
                local made = found()
                return {
                    view = function() return { type = "text", text = made.draw() } end,
                    update = function(_, msg) made.hear(msg) return nil, { { to = "app:told", msg = msg } } end,
                }
            end
            """#),
    ])

    @Test func aProgramRunsInItsDialectAlone() throws {
        let workspace = Workspace(
            program: """
            assert(mod == nil and ui == nil)
            assert(app_api.now() > 1700000000)
            count = 0
            app_api.define { draw = function() return "n" .. count end, hear = function(by) count += by end }
            """,
            dialect: dialect
        )
        var told: [LuauValue] = []
        workspace.answer = { what, message, _ in
            told.append(message)
            return what == "told"
        }
        workspace.reload()
        #expect(workspace.problems.isEmpty, "\(workspace.problems)")
        #expect(workspace.drawing(of: Workspace.shell).tree?.text == "n0")

        workspace.send(.number(2), to: Workspace.shell)
        #expect(workspace.drawing(of: Workspace.shell).tree?.text == "n2")
        #expect(told == [.number(2)])
        #expect(workspace.problems.isEmpty)
    }

    @Test func whatTheAppDoesNotAnswerIsAProblem() {
        let workspace = Workspace(program: #"app_api.define { draw = function() return "" end, hear = function() end }"#, dialect: dialect)
        workspace.reload()
        workspace.send(.number(2), to: Workspace.shell)
        #expect(workspace.problem(of: Workspace.shell)?.message == "this app answers no app:told")
    }

    @Test func itsHostStaysSealed() {
        let workspace = Workspace(program: "app_api.define = nil", dialect: dialect)
        workspace.reload()
        #expect(workspace.problem(of: Workspace.shell) != nil)
    }

    @Test func catchingTheErrorBuysNoMoreTime() {
        var limits = Limits()
        limits.budget = 50_000
        let caught = Workspace(program: "while true do pcall(function() while true do end end) end", limits: limits)
        caught.reload()
        #expect(caught.problem(of: Workspace.shell)?.message.contains("ran out of instructions") == true)

        limits.budget = .max
        limits.seconds = 0.2
        let slow = Workspace(
            program: "local text = string.rep('x', 100000) while true do pcall(function() while true do text:upper() end end) end",
            limits: limits
        )
        let start = ContinuousClock.now
        slow.reload()
        #expect(slow.problem(of: Workspace.shell)?.message.contains("ran out of") == true)
        #expect(ContinuousClock.now - start < .seconds(5))
    }

    @Test(arguments: [
        ("local a = string.rep('a', 900000) local b = string.rep('a', 400000) .. 'b' a:find(b, 1, true)", "too much text to search"),
        ("local a = string.rep('a', 900000) a:split(string.rep('a', 400000) .. 'b')", "too much text to search"),
        ("return " + String(repeating: "(", count: 900) + "1" + String(repeating: ")", count: 900), "recursion"),
    ])
    func noSingleStepHoldsUpTheApp(program: String, says: String) {
        let workspace = Workspace(program: program)
        workspace.reload()
        let message = workspace.problem(of: Workspace.shell)?.message ?? "nothing"
        #expect(message.contains(says), "\(message)")
    }

    @Test func searchingIsAsBefore() {
        let workspace = Workspace(program: """
            local a, b = ("a-b-c"):find("-", 3, true)
            assert(a == 4 and b == 4 and ("x"):find("y") == nil and #("a,b"):split() == 2 and #("a-b-c"):split("-") == 3)
            assert(select("#", string.find("ab", "(a)(b)")) == 4 and not pcall(string.find))
            return mod { view = function() return ui.text "ok" end }
            """)
        workspace.reload()
        #expect(workspace.problems.isEmpty)
    }
}
