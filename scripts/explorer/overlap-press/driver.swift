    func run() throws {
        let old = CGEvent(source: nil)?.location
        defer { if let old { log("restore", ["status": CGWarpMouseCursorPosition(old).rawValue]) } }
        for _ in 0..<25 {
            if front { break }
            pause(0.15)
        }
        guard front else { throw Failure.lostFocus }
        var list = [Button]()
        for _ in 0..<10 {
            list = try buttons("tree")
            if list.contains(where: { $0.name == "Back" }) { break }
            pause(0.35)
        }
        for name in ["Back", "Front", "Custom", "Shared", "Parent", "Child", "Glass", "Shield"] {
            if let b = list.first(where: {$0.name == name}) {
                try press(b, "ax-" + name)
            } else {
                log("missing-" + name)
            }
        }
        guard let back = list.first(where: { $0.name == "Back" }) else { throw Failure.missingButtons }
        try click(back, back.frame.width/2, "pointer-Front")
        try click(back, 16, "pointer-Back")
    }
}

var model = [CChar](repeating: 0, count: 128)
var length = model.count
guard sysctlbyname("hw.model", &model, &length, nil, 0) == 0,
      String(cString: model).hasPrefix("VirtualMac"), CommandLine.arguments.count == 2,
      let pid = Int32(CommandLine.arguments[1]), AXIsProcessTrusted(), CGPreflightPostEventAccess() else { exit(2) }
NSApplication.shared.setActivationPolicy(.prohibited)
let probe = Probe(pid)
var code: Int32 = 0
probe.log("start", ["voiceOver":NSWorkspace.shared.isVoiceOverEnabled])
do { try probe.run() }
catch { probe.log("failure", ["reason": String(describing: error)]); code = 3 }
probe.log("end", ["voiceOver":NSWorkspace.shared.isVoiceOverEnabled])
print(String(decoding: try JSONSerialization.data(withJSONObject: probe.rows), as: UTF8.self))
exit(code)
