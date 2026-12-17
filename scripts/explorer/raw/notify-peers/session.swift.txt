import AppKit

// Keep the guest's previous application and cursor private to the guest.
var model = [CChar](repeating: 0, count: 128)
var size = model.count
guard sysctlbyname("hw.model", &model, &size, nil, 0) == 0,
      String(cString: model).hasPrefix("VirtualMac") else { exit(2) }
let saved = URL(fileURLWithPath: "prior")
if CommandLine.arguments.last == "save" {
    guard let pid = NSWorkspace.shared.frontmostApplication?.processIdentifier,
          let at = CGEvent(source: nil)?.location else { exit(3) }
    try "\(pid) \(at.x) \(at.y)".write(to: saved, atomically: true, encoding: .utf8)
} else {
    let text = try String(contentsOf: saved, encoding: .utf8).split(separator: " ")
    guard text.count == 3, let pid = Int32(text[0]), let x = Double(text[1]), let y = Double(text[2]),
          let app = NSRunningApplication(processIdentifier: pid) else { exit(4) }
    if NSWorkspace.shared.frontmostApplication?.processIdentifier != pid {
        _ = app.activate(options: [])
        RunLoop.current.run(until: Date().addingTimeInterval(0.35))
    }
    guard CGWarpMouseCursorPosition(CGPoint(x: x, y: y)) == .success,
          NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { exit(5) }
    print("restored")
}
