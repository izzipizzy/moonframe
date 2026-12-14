import CryptoKit
import Foundation

/// A host's data-only projection of one checked, unbound tree. Use a stable,
/// namespaced schema and change it whenever the interpretation changes.
public protocol MoonLayout: Codable, Sendable {
    nonisolated static var schema: String { get }
    nonisolated init?(template: Node)
}

/// One immutable bundle source per instance. Prepare before showing the list,
/// or draw native rows until preparation finishes. Reload on live edits.
@MainActor
public final class MoonTemplate<Layout: MoonLayout> {
    public enum Origin: Sendable {
        // keep-sorted start
        case cached
        case compiled
        case generated
        case overlay
        // keep-sorted end
    }

    private let source: URL
    private let cache: URL?
    private let generated: URL?
    private var pending: Task<(Layout, Origin), Error>?

    public private(set) var layout: Layout?
    public private(set) var origin: Origin?
    public private(set) var problem: String?
    /// Each row cache checks this before reuse, including after a failed edit.
    public private(set) var generation: UInt64 = 0
    /// Notify the host after publishing a new generation.
    public var onChange: () -> Void = {}

    public init(source: URL, cache: URL? = nil, generated: URL? = nil) {
        self.source = source
        self.cache = cache
        self.generated = generated
    }

    /// Starts the same work as prepare(). An immediate open joins this task.
    public func prefetch() {
        guard pending == nil, layout == nil, problem == nil else { return }
        start(overlay: nil)
    }

    public func prepare() async {
        prefetch()
        await finish()
    }

    /// Pass the editor's current source, or nil to re-read the bundle.
    /// An overlay never reads or writes a persistent record.
    public func reload(overlay: String?) async {
        pending?.cancel()
        start(overlay: overlay)
        await finish()
    }

    private func start(overlay: String?) {
        pending = Task.detached(priority: .userInitiated) { [source, cache, generated] in
            if let overlay { return (try Self.compile(overlay), .overlay) }
            let bytes = try Data(contentsOf: source)
            let key = Self.key(bytes)
            if let generated, let plan = Self.decode(generated, key: key) { return (plan, .generated) }
            if let cache, let plan = Self.decode(cache, key: key) { return (plan, .cached) }
            let plan = try Self.compile(String(validating: bytes, as: UTF8.self))
            try Task.checkCancellation()
            if let cache { try? Self.write(plan, key: key, to: cache) }
            return (plan, .compiled)
        }
    }

    private func finish() async {
        while let task = pending {
            let result = await task.result
            // A newer edit supersedes this task, or another waiter published it.
            guard pending == task else { continue }
            pending = nil
            switch result {
            case .success(let (plan, origin)):
                layout = plan
                self.origin = origin
                problem = nil
            case .failure(let error):
                layout = nil
                origin = nil
                problem = String(describing: error)
            }
            generation &+= 1
            onChange()
        }
    }

    /// Called by a host-side build tool linked with the same layout type.
    @concurrent public static func generate(source: URL, to output: URL) async throws {
        let bytes = try Data(contentsOf: source)
        let plan = try compile(String(validating: bytes, as: UTF8.self))
        try write(plan, key: key(bytes), to: output)
    }

    nonisolated private static func compile(_ source: String?) throws -> Layout {
        guard let source else { throw LuauError("expected UTF-8 template source") }
        let (vm, _, _) = try Module.sealedVM(chunk: "main.luau", components: [], limits: Limits(), log: { _ in })
        try vm.load(source, name: "main.luau")
        try vm.call(results: 1)
        guard vm.topIsTable, vm.keys() == ["view"] else {
            throw LuauError("a template returns only a view; use Workspace for stateful mods")
        }
        vm.pushRawField("view")
        guard vm.topIsNullaryFunction else { throw LuauError("a template needs view() without state, app or props") }
        // No state, app lens, props or providers enter this VM.
        try vm.call(results: 1)
        let (root, functions) = try vm.readNodeKeepingFunctions()
        guard let root, functions.isEmpty, !root.hasProblems, !root.hasGaps,
              let plan = Layout(template: root) else {
            throw LuauError("expected a static tree matching \(Layout.schema)")
        }
        return plan
    }

    // Bind the exact bytes we evaluated to the runtime and host contracts.
    nonisolated private static func key(_ source: Data) -> Data {
        var hash = SHA256()
        hash.update(data: Data("MoonKit.template.1\0".utf8))
        hash.update(data: Data(SHA256.hash(data: Data(prelude.utf8))))
        hash.update(data: Data(SHA256.hash(data: Data(Layout.schema.utf8))))
        hash.update(data: source)
        return Data(hash.finalize())
    }

    nonisolated private static func write(_ layout: Layout, key: Data, to url: URL) throws {
        let payload = try PropertyListEncoder().encode(layout)
        let checksum = Data(SHA256.hash(data: key + payload))
        try (checksum + payload).write(to: url, options: .atomic)
    }

    nonisolated private static func decode(_ url: URL, key: Data) -> Layout? {
        guard let record = try? Data(contentsOf: url), record.count > SHA256.byteCount else { return nil }
        let payload = record.dropFirst(SHA256.byteCount)
        guard record.prefix(SHA256.byteCount).elementsEqual(SHA256.hash(data: key + payload)) else { return nil }
        return try? PropertyListDecoder().decode(Layout.self, from: payload)
    }
}
