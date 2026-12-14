import Foundation
import MoonKit
import MoonUI
import Testing

/// Only public APIs and resources available to a downstream app.
@Test func packageShipsComponentsAndTemplates() async throws {
    let root = URL.temporaryDirectory.appending(path: UUID().uuidString)
    try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
    defer { try? FileManager.default.removeItem(at: root) }
    let folders = Folders(builtin: root)
    let badge = try #require(folders.read("components/pr-badge.luau"))
    #expect(!badge.isEmpty)

    let source = root.appending(path: "main.luau")
    let script = #"return mod { view = function() return ui.text "Hello {name}" end }"#
    try script.write(to: source, atomically: true, encoding: .utf8)
    let template = MoonTemplate<Greeting>(source: source)
    await template.prepare()
    let greeting = try #require(template.layout)
    #expect(greeting.text.bind("MoonKit") == "Hello MoonKit")
}

private nonisolated struct Greeting: MoonLayout {
    static let schema = "distribution.greeting.v1"
    let text: MoonText

    init?(template: Node) {
        guard let value = template.text else { return nil }
        text = MoonText(value, slot: "name")
    }
}
