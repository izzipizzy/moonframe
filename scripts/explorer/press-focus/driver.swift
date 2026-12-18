    func state(_ list: [Button]) -> Row {
        var result: Row = [:]
        var focused: CFTypeRef?
        result["query"] = AXUIElementCopyAttributeValue(
            app, kAXFocusedUIElementAttribute as CFString, &focused).rawValue
        if let focused, CFGetTypeID(focused) == AXUIElementGetTypeID() {
            let node = focused as! AXUIElement
            result["role"] = attr(node, kAXRoleAttribute) as? String
            result["focus"] = list.first(where: { CFEqual(node, $0.node) })?.name ?? "unmatched"
        }
        result["flags"] = list.filter { attr($0.node, kAXFocusedAttribute) as? Bool == true }.map { $0.name }
        if let draft = list.first(where: { $0.name == "Draft" }),
           let value = attr(draft.node,kAXValueAttribute) as? String,
           value.hasPrefix("seed"), value.dropFirst(4).allSatisfy({ $0 == "d" }) {
            result["length"] = value.count
        }
        return result
    }

    func typeD() throws {
        for down in [true, false] {
            guard front, current() == keyboard,
                  let event = CGEvent(keyboardEventSource: nil, virtualKey: 2, keyDown: down)
            else { throw Failure.lostFocus }
            event.flags = []
            event.post(tap: .cghidEventTap)
        }
        pause(0.27)
    }

    func run() throws {
        let old = CGEvent(source: nil)?.location
        defer { if let old { log("restore", ["status": CGWarpMouseCursorPosition(old).rawValue]) } }
        for _ in 0..<25 {
            if front { break }
            pause(0.15)
        }
        var list = [Button]()
        for _ in 0..<12 {
            list = try buttons("tree")
            if list.count == 10 { break }
            pause(0.3)
        }
        func find(_ label: String) throws -> Button {
            guard let b = list.first(where: { $0.name == label }) else { throw Failure.missingButtons }
            return b
        }
        let draft = try find("Draft")
        try click(draft, 20, "start-draft")
        try typeD()
        log("initial", state(list))
        for (kind, name) in [
            ("ax","Plain"), ("ax","Explicit"), ("ax","OptIn"), ("ax","Keep"),
            ("ax","Parent"), ("ax","Child"), ("ax","Back"), ("ax","Disabled"),
            ("focus","Plain"), ("focus","Disabled"), ("focus","Draft"),
            ("pointer","Plain"), ("pointer","Keep"), ("pointer","Back")
        ] {
            let target = try find(name)
            let reset = name == "Draft" ? try find("Plain") : draft
            try click(reset, 20, "reset")
            let before = state(list)
            guard front else { throw Failure.lostFocus }
            let start = now()
            var record: Row = ["before":before,"begin":start,"id":kind+"-"+name]
            if kind == "pointer" {
                try click(target, target.frame.width/2, "pointer")
            } else {
                if kind == "ax" {
                    record["status"] = AXUIElementPerformAction(target.node,kAXPressAction as CFString).rawValue
                } else {
                    var settable = DarwinBoolean(false)
                    record["writableQuery"] = AXUIElementIsAttributeSettable(
                        target.node,kAXFocusedAttribute as CFString,&settable).rawValue
                    record["writable"] = settable.boolValue
                    record["status"] = AXUIElementSetAttributeValue(
                        target.node,kAXFocusedAttribute as CFString,kCFBooleanTrue).rawValue
                }
                pause(0.27)
            }
            record["after"] = state(list)
            record["key"] = now()
            try typeD()
            record["typed"] = state(list)
            log("trial", record)
        }
        try click(draft, 20, "recover")
        try typeD()
        log("recovered",state(list))
    }
}

let keyboard = current()
var model = [CChar](repeating: 0, count: 128)
var length = model.count
guard sysctlbyname("hw.model", &model, &length, nil, 0) == 0,
      String(cString: model).hasPrefix("VirtualMac"), CommandLine.arguments.count == 2,
      let pid = Int32(CommandLine.arguments[1]), [latin, "com.apple.keylayout.French"].contains(keyboard),
      AXIsProcessTrusted(), CGPreflightPostEventAccess() else { exit(2) }
NSApplication.shared.setActivationPolicy(.prohibited)
let probe = Probe(pid)
var code: Int32 = 0
probe.log("start", ["voiceOver":NSWorkspace.shared.isVoiceOverEnabled,"keyboard":keyboard])
do { try probe.run() }
catch { probe.log("failure", ["reason": String(describing: error)]); code = 3 }
probe.log("end", ["voiceOver":NSWorkspace.shared.isVoiceOverEnabled])
print(String(decoding: try JSONSerialization.data(withJSONObject: probe.rows), as: UTF8.self))
exit(code)
