import Foundation
import MoonKit
import Testing

@testable import InboxExample

@Suite("Typed layouts")
struct TemplateTests {
    typealias Plan = MoonTemplate<InboxLayout>

    @Test func textNeverReinterpretsBoundValues() {
        let value = "{title} 🐑 {other}"
        let plain = MoonText("{title}", slot: "title")
        #expect(plain.isIdentity)
        #expect(plain.bind(value) == value)
        #expect(MoonText("constant", slot: "title").bind(value) == "constant")
        #expect(MoonText("[{title}] {title}", slot: "title").bind(value) == "[\(value)] \(value)")
    }

    @Test func bindsOnlyChangedRowsAndRecoversFromLiveEdits() async throws {
        let app = try Sandbox(["plan": "broken"])
        let cache = app.root.appending(path: "plan")
        let plan = Plan(source: inboxSource, cache: cache)
        let list = Inbox(plan)
        var mail = [
            Mail(id: 1, sender: "Sensitive sender", subject: "Private {sender}", unread: false),
            Mail(id: 2, sender: "{subject}", subject: "🐑", unread: true),
        ]
        await plan.prepare()
        #expect(plan.origin == .compiled)
        let disk = try Data(contentsOf: cache)
        let first = list.prepare(mail)
        #expect(first == Inbox().prepare(mail))
        #expect(list.prepare(mail) == first)
        #expect(list.misses == mail.count)
        mail[0].unread = true
        mail[0].subject = "Updated"
        #expect(list.prepare(mail) == Inbox().prepare(mail))
        #expect(list.misses == mail.count + 1)
        let source = try String(contentsOf: inboxSource, encoding: .utf8)
        await plan.reload(overlay: source.replacingOccurrences(of: "Re: ", with: "Edited "))
        #expect(plan.origin == .overlay)
        #expect(list.prepare(mail)[0].subject == "Edited Updated")
        await plan.reload(overlay: "return mod {")
        #expect(plan.layout == nil)
        #expect(plan.problem != nil)
        #expect(list.prepare(mail) == Inbox().prepare(mail))
        await plan.prepare()
        #expect(plan.layout == nil)
        await plan.reload(overlay: nil)
        #expect(plan.origin == .cached)
        #expect(plan.problem == nil)
        #expect(try Data(contentsOf: cache) == disk)
        #expect(disk.range(of: Data(mail[0].sender.utf8)) == nil)
        #expect(list.prepare([]).isEmpty)
    }

    @Test func generationAndPrefetchRespectSourceAndCorruption() async throws {
        let source = try String(contentsOf: inboxSource, encoding: .utf8)
        let app = try Sandbox(["main.luau": source])
        let file = app.root.appending(path: "main.luau")
        let generated = app.root.appending(path: "generated")
        let cache = app.root.appending(path: "plan")
        try await Plan.generate(source: file, to: generated)
        let plan = Plan(source: file, cache: cache, generated: generated)
        var publications = 0
        plan.onChange = { publications += 1 }
        plan.prefetch()
        plan.prefetch()
        await plan.prepare()
        #expect(publications == 1)
        #expect(plan.origin == .generated)
        #expect(!FileManager.default.fileExists(atPath: cache.path))

        var bytes = try Data(contentsOf: generated)
        let range = try #require(bytes.range(of: Data("envelope".utf8)))
        bytes[range.lowerBound] ^= 1 // still a valid plist string
        try bytes.write(to: generated)
        await plan.reload(overlay: nil)
        #expect(plan.origin == .compiled)
        try bytes.write(to: cache)
        let reopened = Plan(source: file, cache: cache)
        await reopened.prepare()
        #expect(reopened.origin == .compiled)
        await reopened.reload(overlay: nil)
        #expect(reopened.origin == .cached)
        try app.write(source.replacingOccurrences(of: "Re: ", with: "New "), to: "main.luau")
        await reopened.reload(overlay: nil)
        #expect(reopened.origin == .compiled)
        let item = Mail(id: 1, sender: "A", subject: "B", unread: true)
        #expect(Inbox(reopened).prepare([item]).first?.subject == "New B")
        try app.write("broken", to: "main.luau")
        await reopened.reload(overlay: nil)
        #expect(reopened.layout == nil)
    }

    @Test func anEditSupersedesPendingPrefetchAndInvalidatesNativeRows() async throws {
        let source = try String(contentsOf: inboxSource, encoding: .utf8)
        let plan = Plan(source: inboxSource)
        let inbox = Inbox(plan)
        let item = Mail(id: 1, sender: "A", subject: "B", unread: false)
        plan.prefetch()
        #expect(inbox.prepare([item]).first?.subject == "Re: B")
        await plan.reload(overlay: source.replacingOccurrences(of: "Re: ", with: "Live "))
        await plan.prepare()
        #expect(plan.origin == .overlay)
        #expect(inbox.prepare([item]).first?.subject == "Live B")
        await plan.reload(overlay: source.replacingOccurrences(of: "envelope.open", with: "edited.icon"))
        #expect(inbox.prepare([item]).first?.icon == "edited.icon")
        await plan.reload(overlay: source.replacingOccurrences(of: "seen", with: "new"))
        #expect(plan.problem != nil)
        #expect(inbox.prepare([item]).first?.icon == "envelope.open")
    }

    @Test func sharedCachesInvalidateBeforeHostRefresh() async throws {
        let plan = Plan(source: inboxSource)
        let first = Inbox(plan)
        let second = Inbox(plan)
        let mail = [Mail(id: 1, sender: "A", subject: "B", unread: true)]
        var refreshed: [String] = []
        plan.onChange = {
            refreshed.append(contentsOf: first.prepare(mail).map(\.subject))
        }
        await plan.prepare()
        #expect(second.prepare(mail) == Inbox().prepare(mail))
        let source = try String(contentsOf: inboxSource, encoding: .utf8)
        await plan.reload(overlay: source.replacingOccurrences(of: "Re: ", with: "Edited "))
        #expect(second.prepare(mail).first?.subject == "Edited B")
        await plan.reload(overlay: "return mod {")
        #expect(second.prepare(mail) == Inbox().prepare(mail))
        #expect(refreshed == ["Re: B", "Edited B", "Re: B"])
        #expect(first.misses == refreshed.count)
        #expect(second.misses == refreshed.count)
    }

    @Test func concurrentCompilersCanOpenAlongsideWorkspace() async throws {
        let source = try String(contentsOf: inboxSource, encoding: .utf8)
        let plans = (0..<8).map { _ in Plan(source: inboxSource) }
        for plan in plans { plan.prefetch() }
        let workspace = Workspace(program: source)
        workspace.reload()
        #expect(workspace.drawing(of: Workspace.shell).tree?.kind == .list)
        for plan in plans {
            await plan.prepare()
            #expect(plan.origin == .compiled)
        }
    }

    @Test func cacheWriteFailureStillPublishesTheLayout() async throws {
        let app = try Sandbox(["file": ""])
        let plan = Plan(source: inboxSource, cache: app.root.appending(path: "file/plan"))
        await plan.prepare()
        #expect(plan.origin == .compiled)
        #expect(plan.layout != nil)
    }

    nonisolated private struct OtherSchema: MoonLayout {
        static let schema = "example.inbox.v2"
        let seen, new: InboxLayout.Row

        init?(template: Node) {
            guard let plan = InboxLayout(template: template) else { return nil }
            seen = plan.seen
            new = plan.new
        }
    }

    @Test func schemaInvalidatesEvenWhenThePayloadStillDecodes() async throws {
        let app = try Sandbox(["plan": ""])
        let cache = app.root.appending(path: "plan")
        try await Plan.generate(source: inboxSource, to: cache)
        let plan = MoonTemplate<OtherSchema>(source: inboxSource, cache: cache)
        await plan.prepare()
        #expect(plan.origin == .compiled)
        await plan.reload(overlay: nil)
        #expect(plan.origin == .cached)
    }

    @Test func rejectsDynamicViewsEvenWithAnOtherwiseValidLayout() async throws {
        let source = try String(contentsOf: inboxSource, encoding: .utf8)
        for dynamic in [
            source.replacingOccurrences(of: "view =", with: "init = function() return {} end, view ="),
            source.replacingOccurrences(of: "function()", with: "function(state, app) if app.data then return ui.text(app.data) end"),
            source.replacingOccurrences(of: "ui.list {", with: "ui.list { row = function() end,"),
        ] {
            let app = try Sandbox(["main.luau": dynamic])
            let cache = app.root.appending(path: "plan")
            let plan = Plan(source: app.root.appending(path: "main.luau"), cache: cache)
            await plan.prepare()
            #expect(plan.problem != nil)
            #expect(plan.layout == nil)
            #expect(!FileManager.default.fileExists(atPath: cache.path))
            let workspace = app.workspace()
            workspace.reload()
            #expect(workspace.problems.isEmpty)
            #expect(workspace.drawing(of: Workspace.shell).tree?.kind == .list)
        }
    }
}
