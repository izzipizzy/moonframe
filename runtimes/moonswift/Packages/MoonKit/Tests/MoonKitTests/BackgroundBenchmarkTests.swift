import Foundation
import Testing

@testable import MoonKit

/// Repeatable load and update timings for background programs vs foreground.
/// Run optimized with `just bench` in `runtimes/moonswift`.
@Suite("Background benchmarks", .serialized)
struct BackgroundBenchmarkTests {
    private static let program = """
        return mod {
            styles = {
                [".card"] = { padding = 12, radius = 8 },
            },
            init = function() return { count = 0 } end,
            update = function(state, msg)
                state.count = msg
                return state
            end,
            view = function(state)
                return ui.column {
                    class = "card",
                    ui.text { "Count " .. state.count },
                }
            end,
        }
        """

    private func median(_ runs: Int = 15, _ body: () async -> Void) async -> Double {
        let clock = ContinuousClock()
        var times: [Double] = []
        for _ in 0..<runs {
            let start = clock.now
            await body()
            let elapsed = clock.now - start
            times.append(Double(elapsed.components.attoseconds) / 1e15 + Double(elapsed.components.seconds) * 1000)
        }
        return times.sorted()[runs / 2]
    }

    private func report(_ name: String, background: Double, foreground: Double) {
        let ratio = foreground > 0 ? background / foreground : 0
        print(String(
            format: "bench %-28@ bg   %8.3f ms   fg     %8.3f ms   ×%.1f",
            name as NSString, background, foreground, ratio
        ))
    }

    @Test func backgroundProgramLoadAndUpdate() async throws {
        // Warm up the background thread and bytecode cache before timing.
        let warmup = Workspace(program: Self.program, background: true)
        await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
            warmup.ran = { _, _ in done.resume() }
            warmup.reload()
        }
        warmup.stop()

        let bgLoad = await median(11) {
            let ws = Workspace(program: Self.program, background: true)
            await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
                ws.ran = { _, _ in done.resume() }
                ws.reload()
            }
            ws.stop()
        }
        let fgLoad = await median(11) {
            let ws = Workspace(program: Self.program)
            ws.reload()
        }
        report("background load", background: bgLoad, foreground: fgLoad)
        #expect(bgLoad < 50, "background load took \(bgLoad) ms")

        let bgWorkspace = Workspace(program: Self.program, background: true)
        await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
            bgWorkspace.ran = { _, _ in done.resume() }
            bgWorkspace.reload()
        }
        defer { bgWorkspace.stop() }

        let fgWorkspace = Workspace(program: Self.program)
        fgWorkspace.reload()

        var step = 0
        let bgUpdate = await median(25) {
            step += 1
            let n = Double(step)
            await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
                bgWorkspace.ran = { _, _ in done.resume() }
                bgWorkspace.send(.number(n), to: Workspace.shell)
            }
        }
        let fgUpdate = await median(25) {
            step += 1
            fgWorkspace.send(.number(Double(step)), to: Workspace.shell)
        }
        report("background update", background: bgUpdate, foreground: fgUpdate)
        #expect(bgWorkspace.problems.isEmpty)
        #expect(bgWorkspace.drawing(of: Workspace.shell).tree?.children.first?.text != nil)
        #expect(bgUpdate < 20, "background update took \(bgUpdate) ms")
    }
}
