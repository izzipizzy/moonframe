import Foundation
import Synchronization

/// The one thread background programs run on, each a call at a time. It has
/// the stack Luau's recursion needs, which threads otherwise lack.
nonisolated final class ProgramThread: SerialExecutor {
    static let shared = ProgramThread()

    private static let stack = 8 * 1024 * 1024

    private let jobs = Mutex<[UnownedJob]>([])
    private let posted = DispatchSemaphore(value: 0)

    private init() {
        let thread = Thread { [unowned self] in
            while true { runNext() }
        }
        thread.name = "moon.programs"
        thread.stackSize = Self.stack
        thread.qualityOfService = .userInitiated
        thread.start()
    }

    func enqueue(_ job: consuming ExecutorJob) {
        let job = UnownedJob(job)
        jobs.withLock { $0.append(job) }
        posted.signal()
    }

    private func runNext() {
        posted.wait()
        let job = jobs.withLock { $0.removeFirst() }
        autoreleasepool { job.runSynchronously(on: asUnownedSerialExecutor()) }
    }
}

/// Runs one program on `ProgramThread`: its state never leaves here, only
/// the trees it drew and what it sent.
actor ProgramRunner {
    enum Job: Sendable {
        case load
        case update(LuauValue)
        /// Only drawn again, as the context changed.
        case draw
    }

    struct Outcome: Sendable {
        var tree: Node?
        var styles: LuauValue?
        var sends: [Send] = []
        var error: String?
        var worked: Duration = .zero
    }

    nonisolated var unownedExecutor: UnownedSerialExecutor { ProgramThread.shared.asUnownedSerialExecutor() }

    private let source: String
    private let dialect: Dialect?
    private let limits: Limits
    private var module: Module?

    init(source: String, dialect: Dialect?, limits: Limits) {
        self.source = source
        self.dialect = dialect
        self.limits = limits
    }

    func run(_ job: Job, context: LuauValue) -> Outcome {
        let start = ContinuousClock.now
        var outcome = Outcome()
        do throws(LuauError) {
            switch job {
            case .load:
                let loaded = try Module(
                    name: Workspace.shell, file: "main.luau", source: source, previous: nil,
                    components: [], limits: limits, dialect: dialect, log: { _ in }
                )
                outcome.tree = try loaded.view(context)
                outcome.styles = loaded.styles
                outcome.sends = loaded.takePending()
                module = loaded
            case let .update(message):
                outcome.sends = try module?.update(message) ?? []
                outcome.tree = try module?.view(context)
            case .draw:
                outcome.tree = try module?.view(context)
            }
        } catch {
            outcome.error = error.message
        }
        if outcome.sends.count > Workspace.maxMessages {
            outcome.sends = []
            outcome.error = "too many messages at once"
        }
        outcome.worked = ContinuousClock.now - start
        return outcome
    }
}
