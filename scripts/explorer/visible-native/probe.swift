    // Appended to read-only AX and guarded input helpers in os-guard.
    func scan(_ step: String) throws -> [Button] {
        guard front else { throw Failure.lostFocus }
        var buttons = [Button]()
        var fields = [Row]()
        var remaining = 300
        func visit(_ node: AXUIElement, _ depth: Int) {
            guard depth < 20, remaining > 0 else { return }
            remaining -= 1
            let role = attr(node, kAXRoleAttribute) as? String ?? ""
            if role == "AXTextField" || role == "AXTextArea" || role == "AXSearchField" {
                var field: Row = ["role": role]
                field["focused"] = attr(node, kAXFocusedAttribute) as? Bool
                let names = [kAXTitleAttribute, kAXDescriptionAttribute, kAXPlaceholderValueAttribute]
                    .compactMap { attr(node, $0) as? String }
                field["named"] = names.contains("Search people or messages…")
                if let text = attr(node, kAXValueAttribute) as? String {
                    field["length"] = text.utf16.count
                    field["value"] = ["", "b", "か", "かな", "仮", "仮名"].contains(text) ? text : "other"
                }
                if let value = attr(node, kAXSelectedTextRangeAttribute),
                   CFGetTypeID(value) == AXValueGetTypeID() {
                    var range = CFRange()
                    if AXValueGetValue(value as! AXValue, .cfRange, &range) {
                        field["selection"] = [range.location, range.length]
                    }
                }
                if let frame = bounds(node) {
                    field["bounds"] = [frame.minX, frame.minY, frame.width, frame.height]
                }
                fields.append(field)
            }
            if role == kAXButtonRole, let frame = bounds(node) {
                let labels = [kAXTitleAttribute, kAXDescriptionAttribute, kAXValueAttribute]
                    .compactMap { attr(node, $0) as? String }
                for name in ["All", "Example", "Bea", "Kana"] {
                    if let title = labels.first(where: { $0.contains(name) }) {
                        buttons.append(Button(node: node, name: name, frame: frame))
                        if name == "Bea" { log("label", ["nameTimePreview": title.contains("Bea 9:42 Bye")]) }
                        break
                    }
                }
            }
            for child in attr(node, kAXChildrenAttribute) as? [AXUIElement] ?? [] { visit(child, depth + 1) }
        }
        for window in attr(app, kAXWindowsAttribute) as? [AXUIElement] ?? [] { visit(window, 0) }
        log(step, ["buttons": buttons.map { $0.summary }, "fields": fields])
        return buttons
    }

    func focusSources(_ step: String) throws {
        guard front else { throw Failure.lostFocus }
        var report = Row()
        func query(_ owner: AXUIElement, _ name: String) {
            var value: CFTypeRef?
            let status = AXUIElementCopyAttributeValue(owner, kAXFocusedUIElementAttribute as CFString, &value)
            report[name + "Status"] = status.rawValue
            guard let value, CFGetTypeID(value) == AXUIElementGetTypeID() else { return }
            let target = value as! AXUIElement
            var process: pid_t = 0
            guard AXUIElementGetPid(target, &process) == .success, process == pid else { return }
            report[name] = attr(target, kAXRoleAttribute) as? String
        }
        query(AXUIElementCreateSystemWide(), "system")
        query(app, "app")
        if let window = attr(app, kAXFocusedWindowAttribute), CFGetTypeID(window) == AXUIElementGetTypeID() {
            query(window as! AXUIElement, "window")
        }
        log(step, report)
    }

    func tap(_ point: CGPoint) throws {
        try check(point)
        var hit: AXUIElement?
        let status = AXUIElementCopyElementAtPosition(app, Float(point.x), Float(point.y), &hit)
        var report: Row = ["point": [point.x, point.y], "status": status.rawValue]
        if let hit { report["role"] = attr(hit, kAXRoleAttribute) as? String }
        log("search-hit", report)
        for kind in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
            try check(point)
            guard let event = CGEvent(mouseEventSource: nil, mouseType: kind, mouseCursorPosition: point,
                                      mouseButton: .left) else { throw Failure.event }
            event.post(tap: .cghidEventTap)
            pause(0.08)
        }
        pause(0.35)
    }

    func run() throws {
        for _ in 0..<15 { if front { break }; pause(0.2) }
        guard front, supported(), let old = CGEvent(source: nil)?.location else { throw Failure.lostFocus }
        defer { log("restore-pointer", ["status": CGWarpMouseCursorPosition(old).rawValue]) }
        focus("before")
        var initial = try scan("initial")
        if !initial.contains(where: { $0.name == "Bea" }) {
            pause(1)
            initial = try scan("retry")
        }
        guard let all = initial.first(where: { $0.name == "All" }),
              let bea = initial.first(where: { $0.name == "Bea" }),
              bea.frame.height > 0 else { throw Failure.missingButtons }
        let center = CGPoint(x: bea.frame.midX, y: bea.frame.midY)
        try check(center)
        var hit: AXUIElement?
        let status = AXUIElementCopyElementAtPosition(app, Float(center.x), Float(center.y), &hit)
        var target = hit
        var depth = -1
        for distance in 0..<10 {
            guard let item = target else { break }
            if CFEqual(item, bea.node) { depth = distance; break }
            guard let parent = attr(item, kAXParentAttribute), CFGetTypeID(parent) == AXUIElementGetTypeID() else { break }
            target = (parent as! AXUIElement)
        }
        log("row-hit", ["status": status.rawValue, "depth": depth,
                        "role": hit.flatMap { attr($0, kAXRoleAttribute) as? String } ?? "none"])
        guard front else { throw Failure.lostFocus }
        let started = now()
        let press = AXUIElementPerformAction(bea.node, kAXPressAction as CFString)
        log("press", ["status": press.rawValue, "post": [started]])
        pause(0.5)
        try tap(CGPoint(x: center.x, y: all.frame.minY - 20))
        focus("clicked")
        try key(11, "b", 0.55)
        focus("typed")
        _ = try scan("filtered")
        try focusSources("typed-sources")
        try key(51, "delete", 0.5)
        _ = try scan("clear")
        for step in ["mark", "replace", "commit"] {
            try key(9, step, 0.5)
            focus("focus-" + step)
            _ = try scan("rows-" + step)
        }
        try focusSources("commit-sources")
        try key(51, "delete-final", 0.5)
        _ = try scan("after-delete")
    }
}

var model = [CChar](repeating: 0, count: 128)
var length = model.count
guard sysctlbyname("hw.model", &model, &length, nil, 0) == 0,
      String(cString: model).hasPrefix("VirtualMac"), AXIsProcessTrusted(),
      CGPreflightPostEventAccess() else { exit(2) }
NSApplication.shared.setActivationPolicy(.prohibited)
let workspace = NSWorkspace.shared
guard CommandLine.arguments.count == 2, let pid = Int32(CommandLine.arguments[1]),
      let front = workspace.frontmostApplication else { exit(2) }
if pid == 0 {
    guard supported(), !workspace.isVoiceOverEnabled else { exit(4) }
    print(front.processIdentifier)
    exit(0)
}
guard let path = NSRunningApplication(processIdentifier: pid)?.executableURL,
      ["gpui-parallel", "rune-parallel"].contains(path.lastPathComponent),
      path.deletingLastPathComponent().resolvingSymlinksInPath().path ==
        URL(fileURLWithPath: FileManager.default.currentDirectoryPath).resolvingSymlinksInPath().path
else { exit(5) }
let probe = Probe(pid)
var code: Int32 = 0
do { try probe.run() }
catch { probe.log("failure", ["reason": String(describing: error)]); code = 3 }
print(String(decoding: try JSONSerialization.data(withJSONObject: probe.rows), as: UTF8.self))
exit(code)
