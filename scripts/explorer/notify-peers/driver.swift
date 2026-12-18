import AppKit
import QuartzCore

var model = [CChar](repeating: 0, count: 128)
var size = model.count
guard sysctlbyname("hw.model", &model, &size, nil, 0) == 0,
      String(cString: model).hasPrefix("VirtualMac"), AXIsProcessTrusted(), CGPreflightPostEventAccess(),
      let pid = Int32(CommandLine.arguments[1]) else { exit(2) }

func windows() -> [(Int, CGRect)] {
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
    return all.compactMap { info in
        guard (info[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value == pid,
              info[kCGWindowLayer as String] as? Int == 0,
              let n = info[kCGWindowNumber as String] as? Int,
              let bounds = info[kCGWindowBounds as String] as? [String:Any],
              let rect = CGRect(dictionaryRepresentation: bounds as CFDictionary),
              rect.width >= 320 && rect.height >= 200 else { return nil }
        return (n,rect)
    }
}

func emit(_ nums: [Int]) {
    print(nums.map(String.init).joined(separator:" "))
    fflush(stdout)
}

let app = AXUIElementCreateApplication(pid)
func arrange(_ width: Int, _ x: Int) -> Bool {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(app, kAXWindowsAttribute as CFString, &value) == .success,
          let list = value as? [AXUIElement] else { return false }
    for win in list {
        var s: CFTypeRef?
        var sz = CGSize.zero
        guard AXUIElementCopyAttributeValue(win, kAXSizeAttribute as CFString, &s) == .success,
              let s, AXValueGetValue(s as! AXValue, .cgSize, &sz), Int(sz.width) == width else { continue }
        var pos = CGPoint(x:x,y:160)
        guard let p = AXValueCreate(.cgPoint,&pos),
              AXUIElementSetAttributeValue(win, kAXPositionAttribute as CFString,p) == .success,
              AXUIElementPerformAction(win, kAXRaiseAction as CFString) == .success else { return false }
        return true
    }
    return false
}

while let line = readLine() {
    let args = line.split(separator:" ").compactMap { Int($0) }
    let width=args[0], tag=args[1], lane=args[2]
    if width == 0 {
        emit(windows().flatMap { [$0.0,Int($0.1.width),Int($0.1.minX),Int($0.1.minY)] })
        continue
    }
    if tag == 0 {
        emit([arrange(width, lane) ? 1 : 0])
        continue
    }
    guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
          let (id,rect) = windows().first, Int(rect.width) == width else { emit([-1]); continue }
    let p = CGPoint(x:rect.minX+rect.width*(CGFloat(lane)+0.5)/4,y:rect.midY)
    let down = CGEvent(mouseEventSource:nil, mouseType:.leftMouseDown, mouseCursorPosition:p, mouseButton:.left)
    let up = CGEvent(mouseEventSource:nil, mouseType:.leftMouseUp, mouseCursorPosition:p, mouseButton:.left)
    guard let down, let up else { exit(5) }
    down.setIntegerValueField(.eventSourceUserData,value:Int64(tag))
    up.setIntegerValueField(.eventSourceUserData,value:Int64(tag))
    let at = Int(mach_absolute_time())
    down.post(tap:.cghidEventTap)
    usleep(18000)
    up.post(tap:.cghidEventTap)
    emit([id,at,Int(mach_absolute_time())])
}
