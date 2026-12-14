import Foundation
import Testing

@testable import MoonKit

/// Programs run off the main thread.
@Suite("Background programs")
struct BackgroundTests {
    private func started(_ source: String, limits: Limits = Limits()) -> Workspace {
        let workspace = Workspace(program: source, limits: limits, background: true)
        workspace.reload()
        return workspace
    }

    /// Waits for `workspace` to answer everything, without holding up the
    /// main thread it answers on.
    private func settle(_ workspace: Workspace) async throws {
        let end = ContinuousClock.now + .seconds(10)
        while workspace.isAnswering {
            try #require(ContinuousClock.now < end, "it never answered")
            try await Task.sleep(for: .milliseconds(1))
        }
    }

    private let counter = """
        return mod {
            init = function() return { heard = {} }, { send "app:told" "init" } end,
            update = function(state, msg)
                if msg == "boom" then error("boom") end
                table.insert(state.heard, msg)
                return state, { send "app:told" (msg), send "app:told" (msg) }
            end,
            view = function(state) return ui.text { text = table.concat(state.heard, " ") } end,
        }
        """

    @Test func itAnswersInOrderAndSaysWhy() async throws {
        let workspace = started(counter)
        var told: [(LuauValue?, Int)] = []
        var runs: [LuauValue?] = []
        workspace.ran = { cause, took in
            #expect(took > .zero)
            runs.append(cause.message)
        }
        workspace.answer = { what, _, _ in
            told.append((workspace.cause.message, workspace.cause.number))
            return what == "told"
        }
        #expect(workspace.drawing(of: Workspace.shell).tree == nil, "nothing yet")
        for word in ["a", "b", "c"] { workspace.send(.string(word), to: Workspace.shell) }
        #expect(workspace.isAnswering)
        try await settle(workspace)
        #expect(workspace.drawing(of: Workspace.shell).tree?.text == "a b c")
        #expect(workspace.settled == 1)
        #expect(runs == [nil, .string("a"), .string("b"), .string("c")])
        #expect(told.map(\.0) == [nil, .string("a"), .string("a"), .string("b"), .string("b"), .string("c"), .string("c")])
        #expect(Set(told.map(\.1)).count == 4, "one number for each message")
    }

    @Test func theMainThreadStaysFreeWhileItRuns() async throws {
        var limits = Limits()
        limits.budget = .max
        limits.seconds = 1
        let start = ContinuousClock.now
        let workspace = started("local text = string.rep('x', 1000) while true do text:upper() end", limits: limits)
        #expect(ContinuousClock.now - start < .milliseconds(900), "loading held up the main thread")
        var took = Duration.zero
        workspace.ran = { took = $1 }
        // The main thread takes turns while the program still loads.
        try await Task.sleep(for: .milliseconds(1))
        #expect(workspace.isAnswering)
        try await settle(workspace)
        #expect(workspace.problem(of: Workspace.shell)?.message.contains("ran out of time") == true)
        #expect(took > .milliseconds(900))
    }

    @Test func contextRedrawsTheProgramAndPreservesLoadErrors() async throws {
        let workspace = started("return mod { view = function(_, app) return ui.text { tostring(app.dark) } end }")
        try await settle(workspace)
        #expect(workspace.drawing(of: Workspace.shell).tree?.text == "false")
        workspace.context.dark = true
        try await settle(workspace)
        #expect(workspace.drawing(of: Workspace.shell).tree?.text == "true")

        let broken = started("return mod {")
        try await settle(broken)
        let problem = try #require(broken.problem(of: Workspace.shell))
        broken.context.dark = true
        try await settle(broken)
        #expect(broken.problem(of: Workspace.shell)?.message == problem.message)
    }

    @Test func anErrorShowsUntilItDrawsAgain() async throws {
        let workspace = started(counter)
        workspace.answer = { _, _, _ in true }
        workspace.send(.string("boom"), to: Workspace.shell)
        try await settle(workspace)
        #expect(workspace.problem(of: Workspace.shell)?.message.contains("boom") == true)
        workspace.send(.string("on"), to: Workspace.shell)
        try await settle(workspace)
        #expect(workspace.problem(of: Workspace.shell) == nil)
        #expect(workspace.drawing(of: Workspace.shell).tree?.text == "on")
    }

    @Test func onceStoppedItSaysNothingMore() async throws {
        let workspace = started(counter)
        var told = 0
        workspace.answer = { _, _, _ in
            told += 1
            return true
        }
        workspace.send(.string("a"), to: Workspace.shell)
        let beforeStop = workspace.settled
        workspace.stop()
        #expect(!workspace.isAnswering)
        #expect(workspace.settled > beforeStop, "stopping drops pending control choices")
        workspace.send(.string("b"), to: Workspace.shell)
        try await Task.sleep(for: .milliseconds(100))
        #expect(told == 0)
        #expect(workspace.drawing(of: Workspace.shell).tree == nil)
        #expect(!workspace.isAnswering)
    }

    @Test func anAnswerCanStopIt() async throws {
        let workspace = started(counter)
        var told = 0
        workspace.answer = { _, _, _ in
            told += 1
            if told == 2 { workspace.stop() }
            return true
        }
        workspace.send(.string("a"), to: Workspace.shell)
        try await settle(workspace)
        #expect(told == 2, "once from init, and the first of the two that `a` sends")
    }

    @Test func itSendsOnlySoMuchAtOnce() async throws {
        let workspace = started("""
            return mod {
                init = function()
                    local sends = {}
                    for i = 1, 1001 do sends[i] = send "app:told" (i) end
                    return {}, sends
                end,
                view = function() return ui.text "x" end,
            }
            """)
        var told = 0
        workspace.answer = { _, _, _ in
            told += 1
            return true
        }
        try await settle(workspace)
        #expect(told == 0)
        #expect(workspace.problem(of: Workspace.shell)?.message == "too many messages at once")
    }

    @Test func itIsLetGoWhileItRuns() async throws {
        weak var gone: Workspace?
        do {
            let workspace = started(counter)
            workspace.send(.string("a"), to: Workspace.shell)
            gone = workspace
        }
        let end = ContinuousClock.now + .seconds(5)
        while gone != nil, ContinuousClock.now < end { try await Task.sleep(for: .milliseconds(5)) }
        #expect(gone == nil)
    }

    @Test func itCannotSetItselfOff() async throws {
        let workspace = started("""
            return mod {
                init = function() return { n = 0 }, { send "shell" "again" } end,
                update = function(state) state.n += 1 return state, { send "shell" "again" } end,
                view = function(state) return ui.text { text = `{state.n}` } end,
            }
            """)
        try await settle(workspace)
        #expect(workspace.drawing(of: Workspace.shell).tree?.text == "0")
        #expect(workspace.problem(of: Workspace.shell)?.message == "this app answers no shell")
    }

    @Test func deepSourceIsRefusedNotACrash() async throws {
        let workspace = started("return " + String(repeating: "(", count: 900) + "1" + String(repeating: ")", count: 900))
        try await settle(workspace)
        #expect(workspace.problem(of: Workspace.shell)?.message.contains("recursion") == true)
    }

    @Test func itKeepsItsOwnStyles() async throws {
        let workspace = started("""
            return mod {
                styles = {
                    [".accent"] = { padding = 14 },
                },
                view = function() return ui.text { "styled", class = "accent" } end,
            }
            """)
        try await settle(workspace)
        let tree = try #require(workspace.drawing(of: Workspace.shell).tree)
        let rule = workspace.stylesheet(for: Workspace.shell).resolve(tree)
        #expect(rule.padding?.top == 14)
    }
}
