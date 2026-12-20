import Foundation
import MoonKit

/// One sample per process so the VM's in-memory chunk cache starts empty.
package enum InboxBenchmark: String, CaseIterable {
    // keep-sorted start
    case cached
    case cold
    case generated
    case native
    case prefetched
    case workspace
    // keep-sorted end

    @MainActor package func run(in folder: URL) async throws {
        let start = ContinuousClock.now
        func makeTemplate() -> MoonTemplate<InboxLayout>? {
            guard self != .workspace, self != .native else { return nil }
            let source = folder.appending(path: "inbox.luau")
            if self == .generated {
                return MoonTemplate(source: source, generated: folder.appending(path: "generated.plan"))
            }
            return MoonTemplate(source: source, cache: folder.appending(path: "inbox.plan"))
        }
        var template: MoonTemplate<InboxLayout>?
        if self == .prefetched {
            template = makeTemplate()
            template?.prefetch()
            await template?.prepare()
        }
        let ready = ContinuousClock.now
        let mail = (1...80).map {
            Mail(id: $0, sender: "Sender \($0)", subject: "Message \($0) 🐑", unread: $0.isMultiple(of: 2))
        }
        let open = ContinuousClock.now
        if self != .prefetched { template = makeTemplate() }
        let inbox = Inbox(template)
        var draw: ((Mail) -> Face)?
        if self == .workspace {
            let app = Workspace(folders: Folders(builtin: folder, library: nil))
            app.reload()
            guard let rows = app.drawing(of: Workspace.shell).tree?.lazyRows else { throw LuauError("no rows") }
            draw = { item in
                let key = LuauValue.fields([
                    "sender": .string(item.sender), "subject": .string(item.subject), "unread": .bool(item.unread),
                ])
                let node = app.part(rows.function, key: key, of: Workspace.shell)
                return Face(node)
            }
        }
        await template?.prepare()
        let setup = ContinuousClock.now
        let faces = inbox.prepare(mail, draw: draw)
        let end = ContinuousClock.now
        guard faces == Inbox().prepare(mail) else { throw LuauError("rows differ") }
        switch (self, template?.origin) {
        case (.cold, .compiled), (.cached, .cached), (.prefetched, .cached), (.generated, .generated),
             (.native, nil), (.workspace, nil): break
        default: throw LuauError(template?.problem ?? "wrong cache path")
        }
        func ms(_ duration: Duration) -> Double {
            Double(duration.components.seconds) * 1000 + Double(duration.components.attoseconds) / 1e15
        }
        print(ms(ready - start), ms(setup - open), ms(end - setup), ms(end - open), ms(end - start))
    }
}

private extension Face {
    init(_ node: Node) {
        let labels = node.children.last?.children
        self.init(
            sender: labels?.first?.text ?? "", subject: labels?.last?.text ?? "",
            icon: node.children.first?.text ?? "", bold: labels?.first?.props["style"]?["weight"]?.string == "bold"
        )
    }
}
