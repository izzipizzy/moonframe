// Only the two private test apps in a reserved VirtualMac receive events.
import AppKit
import Carbon

typealias Row = [String: Any]
func now() -> Int64 { Int64(Date().timeIntervalSince1970 * 1e6) }
func pause(_ seconds: Double) { Thread.sleep(forTimeInterval: seconds) }
func attr(_ node: AXUIElement, _ key: String) -> CFTypeRef? {
    var result: CFTypeRef?
    guard AXUIElementCopyAttributeValue(node, key as CFString, &result) == .success else { return nil }
    return result
}

func sourceID(_ source: TISInputSource) -> String {
    guard let p = TISGetInputSourceProperty(source, kTISPropertyInputSourceID) else { return "" }
    return Unmanaged<CFString>.fromOpaque(p).takeUnretainedValue() as String
}

func current() -> String { sourceID(TISCopyCurrentKeyboardInputSource().takeRetainedValue()) }
func sources() -> [TISInputSource] {
    TISCreateInputSourceList(nil, true).takeRetainedValue() as? [TISInputSource] ?? []
}
func enabled(_ source: TISInputSource) -> Bool {
    guard let p = TISGetInputSourceProperty(source, kTISPropertyInputSourceIsEnabled) else { return false }
    return Unmanaged<CFBoolean>.fromOpaque(p).takeUnretainedValue() == kCFBooleanTrue
}

let latin = "com.apple.keylayout.US"
let parentID = "com.apple.inputmethod.Kotoeri.RomajiTyping"
let japanese = parentID + ".Japanese"
enum Failure: Error { case lostFocus, badOwner, missingButtons, invalidPoint, inputSource, event }

struct Button {
    let node: AXUIElement
    let name: String
    let frame: CGRect
    var summary: Row {
        var names: CFArray?
        let result = AXUIElementCopyActionNames(node, &names)
        var row: Row = ["name": name, "bounds": [frame.minX, frame.minY, frame.width, frame.height],
                        "actionsStatus": result.rawValue,
                        "press": (names as? [String] ?? []).contains(kAXPressAction)]
        row["enabled"] = attr(node, kAXEnabledAttribute) as? Bool
        return row
    }
}

func bounds(_ node: AXUIElement) -> CGRect? {
    guard let pos = attr(node, kAXPositionAttribute), let size = attr(node, kAXSizeAttribute),
          CFGetTypeID(pos) == AXValueGetTypeID(), CFGetTypeID(size) == AXValueGetTypeID() else { return nil }
    var origin = CGPoint.zero, extent = CGSize.zero
    guard AXValueGetValue(pos as! AXValue, .cgPoint, &origin),
          AXValueGetValue(size as! AXValue, .cgSize, &extent) else { return nil }
    return CGRect(origin: origin, size: extent)
}

final class Probe {
    let pid: Int32
    let app: AXUIElement
    var rows = [Row]()
    var restored = true

    init(_ pid: Int32) {
        self.pid = pid
        app = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(app, 0.5)
    }

    func log(_ step: String, _ data: Row = [:]) {
        rows.append(data.merging(["step": step, "us": now()]) { a, _ in a })
    }

    var front: Bool { NSWorkspace.shared.frontmostApplication?.processIdentifier == pid }
    func focus(_ step: String) {
        var record: Row = ["front": front, "jp": current() == japanese]
        if let value = attr(app, kAXFocusedUIElementAttribute), CFGetTypeID(value) == AXUIElementGetTypeID() {
            let element = value as! AXUIElement
            record["role"] = attr(element, kAXRoleAttribute) as? String
            record["focused"] = attr(element, kAXFocusedAttribute) as? Bool
            record["characters"] = attr(element, kAXNumberOfCharactersAttribute) as? Int
        }
        record["focusedWindow"] = attr(app, kAXFocusedWindowAttribute) != nil
        log(step, record)
    }

    func buttons(_ step: String) throws -> [Button] {
        guard front else { throw Failure.lostFocus }
        var found = [Button]()
        func visit(_ node: AXUIElement, depth: Int) {
            guard depth < 20 else { return }
            if attr(node, kAXRoleAttribute) as? String == kAXButtonRole,
               let title = [kAXTitleAttribute, kAXDescriptionAttribute, kAXValueAttribute]
                  .compactMap({ attr(node, $0) as? String }).first(where: { ["Synchronize", "Connect"].contains($0) }),
               let frame = bounds(node) {
                found.append(Button(node: node, name: title, frame: frame))
            }
            for child in attr(node, kAXChildrenAttribute) as? [AXUIElement] ?? [] {
                visit(child, depth: depth + 1)
            }
        }
        for window in attr(app, kAXWindowsAttribute) as? [AXUIElement] ?? [] { visit(window, depth: 0) }
        found.sort { $0.frame.minY < $1.frame.minY }
        log(step, ["buttons": found.map { $0.summary }])
        return found
    }

    func scan(_ state: String) throws -> [Button] {
        for _ in 0..<8 {
            let found = try buttons(state)
            if found.map({ $0.name }) == ["Synchronize", "Synchronize", "Connect"],
               found[0].frame.maxY <= found[1].frame.minY,
               found[1].frame.maxY <= found[2].frame.minY { return found }
            pause(0.4)
        }
        throw Failure.missingButtons
    }

    func press(_ button: Button, _ step: String) throws {
        guard front else { throw Failure.lostFocus }
        let start = now()
        let status = AXUIElementPerformAction(button.node, kAXPressAction as CFString)
        log(step, ["begin": start, "status": status.rawValue])
        pause(0.55)
    }

    func check(_ point: CGPoint) throws {
        guard front, let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                                               kCGNullWindowID) as? [Row],
              let top = windows.first(where: { item in
                  guard item[kCGWindowLayer as String] as? Int == 0,
                        let data = item[kCGWindowBounds as String] as? Row,
                        let frame = CGRect(dictionaryRepresentation: data as CFDictionary) else { return false }
                  return frame.contains(point)
              }), (top[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value == pid
        else { throw Failure.badOwner }
    }

    func click(_ button: Button, _ x: CGFloat, _ step: String) throws {
        let point = CGPoint(x: button.frame.minX + x, y: button.frame.midY)
        guard CGDisplayBounds(CGMainDisplayID()).contains(point) else { throw Failure.invalidPoint }
        try check(point)
        var hit: AXUIElement?
        let status = AXUIElementCopyElementAtPosition(app, Float(point.x), Float(point.y), &hit)
        var record: Row = ["point": [point.x, point.y], "hitStatus": status.rawValue,
                           "withinAXFrame": button.frame.contains(point)]
        if let hit {
            record["hitTarget"] = CFEqual(hit, button.node)
            record["hitRole"] = attr(hit, kAXRoleAttribute) as? String
        }
        for kind in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
            try check(point)
            guard let event = CGEvent(mouseEventSource: nil, mouseType: kind, mouseCursorPosition: point,
                                      mouseButton: .left) else { throw Failure.event }
            if kind == .leftMouseDown { record["begin"] = now() }
            event.post(tap: .cghidEventTap)
            if kind == .mouseMoved { pause(0.05) }
        }
        log(step, record)
        pause(0.55)
    }

    func guardPath() throws {
        let old = CGEvent(source: nil)?.location
        defer { if let old { log("restore-pointer", ["status": CGWarpMouseCursorPosition(old).rawValue]) } }
        for state in ["blocked", "ready"] {
            let list = try scan(state)
            try press(list[1], state + "-press")
            try click(list[1], 121, state + "-outside")
            try click(list[1], 20.5, state + "-inside")
            if state == "blocked" { try press(list[2], "connect") }
            else { try press(list[0], "decoy") }
        }
    }

    func key(_ code: CGKeyCode, _ step: String, _ delay: Double) throws {
        guard front else { throw Failure.lostFocus }
        let jp = current() == japanese
        var stamps = [Int64]()
        for down in [true, false] {
            guard front, let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)
            else { throw Failure.lostFocus }
            event.flags = []
            stamps.append(now())
            event.post(tap: .cghidEventTap)
        }
        log(step, ["post": stamps, "jp": jp, "front": front])
        pause(delay)
    }

    func ime(_ delay: Double) throws {
        let old = TISCopyCurrentKeyboardInputSource().takeRetainedValue()
        let list = sources()
        let initial = Set(list.filter(enabled).map(sourceID))
        guard let parent = list.first(where: { sourceID($0) == parentID }),
              let jp = list.first(where: { sourceID($0) == japanese }), front else { throw Failure.inputSource }
        let wasEnabled = enabled(parent)
        defer {
            let status = TISSelectInputSource(old)
            pause(0.4)
            let disable = wasEnabled ? noErr : TISDisableInputSource(parent)
            pause(0.4)
            let source = current() == sourceID(old)
            let same = initial == Set(sources().filter(enabled).map(sourceID))
            restored = same && source
            log("restore", ["status": status, "disable": disable, "source": source, "set": same])
        }
        if !wasEnabled {
            let status = TISEnableInputSource(parent)
            log("enable", ["status": status])
            guard status == noErr else { throw Failure.inputSource }
            pause(0.5)
        }
        let status = TISSelectInputSource(jp)
        pause(0.7)
        focus("selected")
        guard status == noErr && current() == japanese else { throw Failure.inputSource }
        for (code, name) in zip([40, 0, 45, 38, 34], ["k", "a", "n", "j", "i"]) {
            try key(CGKeyCode(code), name, 0.2)
        }
        focus("before-conversion")
        try key(49, "space", delay)
        try key(36, "return-1", delay)
        try key(36, "return-2", 0.8)
        focus("after-conversion")
    }

    func run(_ mode: String) throws {
        for _ in 0..<20 {
            if front { break }
            pause(0.2)
        }
        guard front else { throw Failure.lostFocus }
        focus("initial")
        pause(0.6)
        if mode == "guard" { try guardPath(); return }
        try key(0, "ascii", 0.25)
        try key(51, "clear", 0.25)
        try ime(mode == "quick" ? 0.035 : 0.45)
        guard restored else { throw Failure.inputSource }
        try key(36, "us-return", 0.5)
        focus("end")
    }
}

var model = [CChar](repeating: 0, count: 128)
var length = model.count
guard sysctlbyname("hw.model", &model, &length, nil, 0) == 0,
      String(cString: model).hasPrefix("VirtualMac"), CommandLine.arguments.count == 3,
      let pid = Int32(CommandLine.arguments[1]), current() == latin, AXIsProcessTrusted(),
      CGPreflightPostEventAccess() else { exit(2) }
NSApplication.shared.setActivationPolicy(.prohibited)
let probe = Probe(pid)
var code: Int32 = 0
do { try probe.run(CommandLine.arguments[2]) }
catch { probe.log("failure", ["reason": String(describing: error)]); code = 3 }
print(String(decoding: try JSONSerialization.data(withJSONObject: probe.rows), as: UTF8.self))
exit(code)
