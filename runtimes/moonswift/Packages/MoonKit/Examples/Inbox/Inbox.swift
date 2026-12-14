import Foundation
import MoonKit

package let inboxSource = (Bundle.module.resourceURL ?? Bundle.module.bundleURL).appending(path: "main.luau")

nonisolated package struct InboxLayout: MoonLayout {
    package static let schema = "example.inbox.v1"
    let seen, new: Row

    nonisolated struct Row: Codable, Sendable {
        let sender, subject: MoonText
        let icon: String
        let bold: Bool

        init?(_ node: Node) {
            guard node.kind == .row, node.children.count == 2,
                  node.children[0].kind == .icon, let icon = node.children[0].text,
                  node.children[1].kind == .column else { return nil }
            let labels = node.children[1].children
            guard labels.count == 2, labels.allSatisfy({ $0.kind == .text }),
                  let sender = labels[0].text, let subject = labels[1].text,
                  let weight = labels[0].props["style"]?["weight"]?.string,
                  weight == "regular" || weight == "bold" else { return nil }
            self.sender = MoonText(sender, slot: "sender")
            self.subject = MoonText(subject, slot: "subject")
            self.icon = icon
            bold = weight == "bold"
        }
    }

    package init?(template: Node) {
        guard template.kind == .list, template.children.count == 2,
              let seen = template.children.first(where: { $0.string("key") == "seen" }).flatMap(Row.init),
              let new = template.children.first(where: { $0.string("key") == "new" }).flatMap(Row.init) else { return nil }
        self.seen = seen
        self.new = new
    }
}

struct Mail: Equatable {
    let id: Int
    var sender, subject: String
    var unread: Bool
}

struct Face: Equatable {
    let sender, subject, icon: String
    let bold: Bool
}

extension Face {
    init(_ mail: Mail, layout: InboxLayout?) {
        if let layout {
            let row = mail.unread ? layout.new : layout.seen
            sender = row.sender.bind(mail.sender)
            subject = row.subject.bind(mail.subject)
            icon = row.icon
            bold = row.bold
        } else {
            sender = mail.sender
            subject = "Re: " + mail.subject
            icon = mail.unread ? "envelope" : "envelope.open"
            bold = mail.unread
        }
    }
}

final class Inbox {
    private var rows: [Int: (Mail, Face)] = [:]
    private let template: MoonTemplate<InboxLayout>?
    private var generation: UInt64 = 0
    private(set) var misses = 0

    init(_ template: MoonTemplate<InboxLayout>? = nil) {
        self.template = template
    }

    func prepare(_ mail: [Mail], draw: ((Mail) -> Face)? = nil) -> [Face] {
        if let template, generation != template.generation {
            rows.removeAll()
            generation = template.generation
        }
        var next: [Int: (Mail, Face)] = [:]
        next.reserveCapacity(mail.count)
        let faces = mail.map { item in
            if let hit = rows[item.id], hit.0 == item {
                next[item.id] = hit
                return hit.1
            }
            misses += 1
            let face = draw?(item) ?? Face(item, layout: template?.layout)
            next[item.id] = (item, face)
            return face
        }
        rows = next
        return faces
    }
}
