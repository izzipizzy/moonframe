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

@Test(arguments: [
    "local t; t = setmetatable({}, { __index = function() return t.x end }); return t.x",
    "local function f() local ok, err = pcall(f); if not ok then error(err) end end; f()",
    "local t; t = setmetatable({}, { __tostring = function() return tostring(t) end }); return tostring(t)",
    "local function f() return ('a'):gsub('a', f) end; return f()",
    "local function f() return xpcall(f, f) end; local ok, err = f(); error(tostring(err))",
])
func debugStackLimitCatchesRecursiveCCalls(program: String) async throws {
    let workspace = Workspace(program: program)
    workspace.reload()
    #expect(workspace.problem(of: Workspace.shell) != nil)

    // MoonTemplate compiles on Swift's cooperative pool (512 KB stack on Apple
    // platforms), stricter than an iOS device's 1 MB main thread stack.
    let template = MoonTemplate<Greeting>(source: URL.temporaryDirectory.appending(path: "unused.luau"))
    await template.reload(overlay: program)
    #expect(template.layout == nil)
    #expect(template.problem != nil)
}

private nonisolated struct Greeting: MoonLayout {
    static let schema = "distribution.greeting.v1"
    let text: MoonText

    init?(template: Node) {
        guard let value = template.text else { return nil }
        text = MoonText(value, slot: "name")
    }
}
