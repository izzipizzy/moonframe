// System input is confined to the synthetic window in a reserved VirtualMac.
import AppKit
import Carbon

func now() -> Int64 { Int64(Date().timeIntervalSince1970 * 1e6) }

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

func enabled(_ source: TISInputSource) -> Bool {
    guard let p = TISGetInputSourceProperty(source, kTISPropertyInputSourceIsEnabled) else { return false }
    return Unmanaged<CFBoolean>.fromOpaque(p).takeUnretainedValue() == kCFBooleanTrue
}

let labels = ["Blocked sample", "Allowed sample"]
let jp = "com.apple.inputmethod.Kotoeri.RomajiTyping.Japanese"

struct Probe {
    let pid: Int32
    let app: AXUIElement
    var rows = [[String: Any]]()

    func front() -> Bool {
        NSWorkspace.shared.frontmostApplication?.processIdentifier == pid
    }

    mutating func scan(_ step: String, press: String? = nil) {
        var nodes = [[String: Any]]()
        var target: AXUIElement?
        func visit(_ node: AXUIElement, _ depth: Int) {
            guard depth < 24, nodes.count < 100 else { return }
            let role = attr(node, kAXRoleAttribute) as? String ?? "unknown"
            var row: [String: Any] = ["role": role, "depth": depth]
            for field in [kAXTitleAttribute, kAXDescriptionAttribute, kAXValueAttribute] {
                if let value = attr(node, field) as? String, labels.contains(value) {
                    row[field] = value
                    if role == kAXButtonRole && value == press { target = node }
                }
            }
            if let enabled = attr(node, kAXEnabledAttribute) as? Bool { row["enabled"] = enabled }
            var actions: CFArray?
            if AXUIElementCopyActionNames(node, &actions) == .success {
                row["press"] = (actions as? [String] ?? []).contains(kAXPressAction)
            }
            nodes.append(row)
            for child in attr(node, kAXChildrenAttribute) as? [AXUIElement] ?? [] {
                visit(child, depth + 1)
            }
        }
        if let windows = attr(app, kAXWindowsAttribute) as? [AXUIElement] {
            for window in windows { visit(window, 0) }
        }
        var record: [String: Any] = ["step": step, "us": now(), "nodes": nodes]
        if let target, front() {
            record["result"] = AXUIElementPerformAction(target, kAXPressAction as CFString).rawValue
        }
        rows.append(record)
    }

    mutating func key(_ code: CGKeyCode, _ step: String, flags: CGEventFlags = []) {
        let start = now()
        for down in [true, false] {
            guard front(), let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)
            else { rows.append(["step": "lost-focus"]); return }
            event.flags = flags
            event.post(tap: .cghidEventTap)
        }
        Thread.sleep(forTimeInterval: 0.3)
        rows.append(["step": step, "us": start, "end": now(), "japanese": current() == jp])
    }

    mutating func ime() {
        let old = TISCopyCurrentKeyboardInputSource().takeRetainedValue()
        let sources = TISCreateInputSourceList(nil, true).takeRetainedValue() as? [TISInputSource] ?? []
        guard let japanese = sources.first(where: { sourceID($0) == jp }), front() else {
            rows.append(["step": "unavailable"])
            return
        }
        guard let parent = sources.first(where: { sourceID($0) == "com.apple.inputmethod.Kotoeri.RomajiTyping" })
        else { return }
        let wasEnabled = enabled(parent)
        let initial = Set(sources.filter(enabled).map(sourceID))
        defer {
            let status = TISSelectInputSource(old)
            Thread.sleep(forTimeInterval: 0.4)
            let disable = wasEnabled ? noErr : TISDisableInputSource(parent)
            Thread.sleep(forTimeInterval: 0.4)
            let all = TISCreateInputSourceList(nil, true).takeRetainedValue() as? [TISInputSource] ?? []
            rows.append(["step": "restore", "status": status, "disable": disable,
                         "restored": current() == sourceID(old),
                         "enabledSetRestored": initial == Set(all.filter(enabled).map(sourceID))])
        }
        if !wasEnabled {
            let enable = TISEnableInputSource(parent)
            rows.append(["step": "enable", "status": enable])
            guard enable == noErr else { return }
            Thread.sleep(forTimeInterval: 0.5)
        }
        let status = TISSelectInputSource(japanese)
        Thread.sleep(forTimeInterval: 0.7)
        rows.append(["step": "select", "status": status, "japanese": current() == jp])
        guard status == noErr, current() == jp else { return }
        for (code, name) in zip([40, 0, 45, 38, 34], ["k", "a", "n", "j", "i"]) {
            key(CGKeyCode(code), name)
        }
        key(49, "convert")
        key(36, "commit")
        key(36, "submit")
    }

    mutating func run() {
        scan("first")
        Thread.sleep(forTimeInterval: 0.75)
        scan("repeat")
        key(0, "ascii")
        key(14, "dead", flags: .maskAlternate)
        key(14, "accent")
        key(51, "delete-accent")
        key(51, "delete-ascii")
        ime()
        scan("blocked", press: labels[0])
        Thread.sleep(forTimeInterval: 0.5)
        scan("allowed", press: labels[1])
        Thread.sleep(forTimeInterval: 0.5)
    }
}

NSApplication.shared.setActivationPolicy(.prohibited)
var model = [CChar](repeating: 0, count: 128)
var size = model.count
guard sysctlbyname("hw.model", &model, &size, nil, 0) == 0,
      String(cString: model).hasPrefix("VirtualMac"), CGPreflightPostEventAccess(),
      AXIsProcessTrusted(), CommandLine.arguments.count == 2,
      let pid = Int32(CommandLine.arguments[1]), current() == "com.apple.keylayout.US"
else { exit(2) }
var probe = Probe(pid: pid, app: AXUIElementCreateApplication(pid))
guard probe.front() else { exit(3) }
probe.run()
print(String(decoding: try JSONSerialization.data(withJSONObject: probe.rows), as: UTF8.self))
