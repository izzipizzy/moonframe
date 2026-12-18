// Only the isolated guest display. Keep just RGB at the peer center and numeric IDs.
import AppKit
import QuartzCore
import ScreenCaptureKit

func now() -> Int64 { Int64(CACurrentMediaTime() * 1e6) }

func owner(_ point: CGPoint, _ pid: Int32) -> UInt32 {
    guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
          let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                                   kCGNullWindowID) as? [[String: Any]],
          let row = windows.first(where: { item in
              guard item[kCGWindowLayer as String] as? Int == 0,
                    let bounds = item[kCGWindowBounds as String] as? [String: Any],
                    let rect = CGRect(dictionaryRepresentation: bounds as CFDictionary)
              else { return false }
              return rect.contains(point)
          }), (row[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value == pid,
          let id = row[kCGWindowNumber as String] as? NSNumber else { exit(4) }
    return id.uint32Value
}

func raisePeer(_ pid: Int32) -> String {
    let app = AXUIElementCreateApplication(pid)
    var value: CFTypeRef?
    if AXIsProcessTrusted(),
       AXUIElementCopyAttributeValue(app, kAXWindowsAttribute as CFString, &value) == .success,
       let windows = value as? [AXUIElement] {
        for window in windows {
            var title: CFTypeRef?
            if AXUIElementCopyAttributeValue(window, kAXTitleAttribute as CFString, &title) == .success,
               title as? String == "Provider peer",
               AXUIElementPerformAction(window, kAXRaiseAction as CFString) == .success {
                return "AXRaise"
            }
        }
    }
    for down in [true, false] {
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
              let event = CGEvent(keyboardEventSource: nil, virtualKey: 50, keyDown: down)
        else { exit(5) }
        event.flags = .maskCommand
        event.post(tap: .cghidEventTap)
    }
    return "cycle"
}

@main struct Reveal {
    @MainActor static func main() async throws {
        NSApplication.shared.setActivationPolicy(.prohibited)
        var model = [CChar](repeating: 0, count: 128)
        var length = model.count
        let args = CommandLine.arguments
        guard sysctlbyname("hw.model", &model, &length, nil, 0) == 0,
              String(cString: model).hasPrefix("VirtualMac"),
              CGPreflightScreenCaptureAccess(), CGPreflightPostEventAccess(), args.count == 4,
              let pid = Int32(args[1]), let inbox = UInt32(args[2]), let peer = UInt32(args[3])
        else { exit(2) }
        let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: false)
        guard content.displays.count == 1, let display = content.displays.first,
              display.frame == CGRect(x: 0, y: 0, width: 1280, height: 720),
              let target = content.windows.first(where: {
                  $0.windowID == peer && $0.owningApplication?.processID == pid
              }) else { exit(3) }
        let point = CGPoint(x: target.frame.midX, y: target.frame.midY)
        guard owner(point, pid) == inbox else { exit(6) }
        let start = now()
        let method = raisePeer(pid)
        for _ in 0..<40 {
            try await Task.sleep(nanoseconds: 50_000_000)
            if owner(point, pid) == peer { break }
        }
        guard owner(point, pid) == peer else { exit(7) }
        let raised = now()
        let config = SCStreamConfiguration()
        config.showsCursor = false
        config.width = 1280
        config.height = 720
        let filter = SCContentFilter(display: display, excludingWindows: [])
        var samples = [[Int64]]()
        for delay in [250_000_000, 750_000_000] {
            try await Task.sleep(nanoseconds: UInt64(delay))
            guard owner(point, pid) == peer else { exit(8) }
            let begin = now()
            let image = try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config)
            guard owner(point, pid) == peer, image.width == 1280, image.height == 720,
                  let center = image.cropping(to: CGRect(x: Int(point.x), y: Int(point.y),
                                                         width: 1, height: 1)) else { exit(9) }
            var rgb = [UInt8](repeating: 0, count: 4)
            rgb.withUnsafeMutableBytes { bytes in
                guard let context = CGContext(data: bytes.baseAddress, width: 1, height: 1,
                                              bitsPerComponent: 8, bytesPerRow: 4,
                                              space: CGColorSpaceCreateDeviceRGB(),
                                              bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
                else { exit(10) }
                context.draw(center, in: CGRect(x: 0, y: 0, width: 1, height: 1))
            }
            samples.append([begin, now(), Int64(peer)] + rgb.prefix(3).map { Int64($0) })
        }
        let row: [String: Any] = ["pid": pid, "coveredBy": inbox, "method": method,
            "start": start, "raised": raised, "x": point.x, "y": point.y, "samples": samples]
        print(String(decoding: try JSONSerialization.data(withJSONObject: row), as: UTF8.self))
    }
}
