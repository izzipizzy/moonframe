// Read just the smaller app window's center pixel, including when occluded.
import AppKit
import ScreenCaptureKit

@main struct Peer {
    @MainActor static func main() async throws {
        NSApplication.shared.setActivationPolicy(.prohibited)
        var model = [CChar](repeating: 0, count: 128)
        var length = model.count
        guard sysctlbyname("hw.model", &model, &length, nil, 0) == 0,
              String(cString: model).hasPrefix("VirtualMac"),
              CGPreflightScreenCaptureAccess(), CGPreflightPostEventAccess(),
              let pid = Int32(CommandLine.arguments[1]),
              NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { exit(2) }
        let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: false)
        let windows = content.windows.filter {
            $0.owningApplication?.processID == pid && $0.windowLayer == 0 &&
                ($0.frame.width == 320 || $0.frame.width > 800) && $0.frame.height >= 200
        }.sorted { $0.frame.width > $1.frame.width }
        guard windows.count == 2 else {
            print("window-count", windows.count)
            exit(3)
        }
        let main = windows[0], peer = windows[1]
        let config = SCStreamConfiguration()
        config.width = 160
        config.height = 120
        config.showsCursor = false
        let image = try await SCScreenshotManager.captureImage(
            contentFilter: SCContentFilter(desktopIndependentWindow: peer), configuration: config)
        var rgb = [UInt8](repeating: 0, count: 4)
        guard let center = image.cropping(to: CGRect(x: image.width/2, y: image.height/2,
                                                     width: 1, height: 1)) else { exit(4) }
        rgb.withUnsafeMutableBytes { bytes in
            guard let context = CGContext(data: bytes.baseAddress, width: 1, height: 1,
                                          bitsPerComponent: 8, bytesPerRow: 4,
                                          space: CGColorSpaceCreateDeviceRGB(),
                                          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
            else { exit(4) }
            context.draw(center, in: CGRect(x: 0, y: 0, width: 1, height: 1))
        }
        guard let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                                     kCGNullWindowID) as? [[String: Any]] else { exit(5) }
        let ids = list.compactMap { ($0[kCGWindowNumber as String] as? NSNumber)?.uint32Value }
        guard let m = ids.firstIndex(of: main.windowID), let p = ids.firstIndex(of: peer.windowID)
        else { exit(6) }
        let result: [String: Any] = [
            "pid": pid, "main": main.windowID, "peer": peer.windowID, "front": m < p,
            "rgb": Array(rgb.prefix(3)), "widths": [main.frame.width, peer.frame.width]
        ]
        print(String(decoding: try JSONSerialization.data(withJSONObject: result), as: UTF8.self))
        if p < m, let arg = CommandLine.arguments.dropFirst(2).first, let y = Int(arg) {
            let point = CGPoint(x: 400, y: y + 96)
            guard main.frame.contains(point), !peer.frame.contains(point),
                  let owner = list.first(where: { window in
                      guard window[kCGWindowLayer as String] as? Int == 0,
                            let bounds = window[kCGWindowBounds as String] as? [String: Any],
                            let rect = CGRect(dictionaryRepresentation: bounds as CFDictionary)
                      else { return false }
                      return rect.contains(point)
                  }),
                  (owner[kCGWindowNumber as String] as? NSNumber)?.uint32Value == main.windowID,
                  NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { exit(7) }
            for kind in [CGEventType.leftMouseDown, .leftMouseUp] {
                guard let event = CGEvent(mouseEventSource: nil, mouseType: kind,
                                          mouseCursorPosition: point, mouseButton: .left)
                else { exit(8) }
                event.post(tap: .cghidEventTap)
            }
        }
    }
}
