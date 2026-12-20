import AppKit
import Carbon

func attribute(_ item: AXUIElement, _ key: String) -> CFTypeRef? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(item, key as CFString, &value) == .success else { return nil }
    return value
}

func inspect(_ item: AXUIElement, depth: Int = 0) -> Bool {
    guard depth < 20 else { return false }
    if attribute(item, kAXRoleAttribute) as? String == kAXButtonRole,
       [kAXTitleAttribute, kAXDescriptionAttribute].contains(where: {
           attribute(item, $0) as? String == "Blocked sample"
       }) {
        guard attribute(item, kAXEnabledAttribute) as? Bool == false else {
            print("enabled-or-unknown")
            return true
        }
        print("disabled-press", AXUIElementPerformAction(item, kAXPressAction as CFString).rawValue)
        return true
    }
    let children = attribute(item, kAXChildrenAttribute) as? [AXUIElement] ?? []
    return children.contains { inspect($0, depth: depth + 1) }
}

NSApplication.shared.setActivationPolicy(.prohibited)
var model = [CChar](repeating: 0, count: 128)
var size = model.count
guard sysctlbyname("hw.model", &model, &size, nil, 0) == 0,
      String(cString: model).hasPrefix("VirtualMac"), CGPreflightPostEventAccess(),
      let pid = Int32(CommandLine.arguments[1]),
      NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { exit(2) }
let app = AXUIElementCreateApplication(pid)
if AXIsProcessTrusted() {
    if !inspect(app) { print("no-labelled-button") }
    print("focused-element", attribute(app, kAXFocusedUIElementAttribute) != nil)
} else { print("no-AX-access") }

func key(_ code: CGKeyCode, _ flags: CGEventFlags = []) {
    for down in [true, false] {
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
              let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)
        else { exit(3) }
        event.flags = flags
        event.postToPid(pid)
    }
    Thread.sleep(forTimeInterval: 0.25)
}
let source = TISCopyCurrentKeyboardInputSource().takeRetainedValue()
guard let raw = TISGetInputSourceProperty(source, kTISPropertyInputSourceID) else { exit(4) }
let name = Unmanaged<CFString>.fromOpaque(raw).takeUnretainedValue() as String
guard ["com.apple.keylayout.US", "com.apple.keylayout.ABC"].contains(name) else {
    print("unmatched-input-source")
    exit(0)
}
print(name)
key(0)
key(14, .maskAlternate)
key(14)
