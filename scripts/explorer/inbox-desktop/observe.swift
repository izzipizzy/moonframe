// Guest-only input and window capture. The diff subcommand can run offline on a Mac.
import AppKit
import ScreenCaptureKit

struct Change: Encodable {
    var count = 0
    var left = Int.max, right = -1, top = Int.max, bottom = -1
}

func emit<T: Encodable>(_ value: T) throws {
    let encoder = JSONEncoder()
    encoder.outputFormatting = [.sortedKeys]
    FileHandle.standardOutput.write(try encoder.encode(value))
}

func compare(_ paths: [String]) throws {
    let images = try paths.compactMap { NSBitmapImageRep(data: try Data(contentsOf: URL(fileURLWithPath: $0))) }
    guard images.count == 2, let first = images.first, let last = images.last,
          first.pixelsWide == last.pixelsWide, first.pixelsHigh == last.pixelsHigh,
          first.samplesPerPixel == last.samplesPerPixel, first.samplesPerPixel <= 4,
          !first.isPlanar, !last.isPlanar, first.bitsPerSample == 8, last.bitsPerSample == 8,
          first.bitsPerPixel == last.bitsPerPixel,
          let p = first.bitmapData, let q = last.bitmapData else { exit(11) }
    var result = Change()
    let stride = first.bitsPerPixel / 8
    for y in 0..<first.pixelsHigh {
        for x in 0..<first.pixelsWide {
            let a = p + y * first.bytesPerRow + x * stride
            let b = q + y * last.bytesPerRow + x * stride
            if memcmp(a, b, stride) != 0 {
                result.count += 1
                result.left = min(result.left, x)
                result.right = max(result.right, x)
                result.top = min(result.top, y)
                result.bottom = max(result.bottom, y)
            }
        }
    }
    try emit(result.count > 0 ? result : nil)
}

@main struct Observe {
    @MainActor static func main() async throws {
        NSApplication.shared.setActivationPolicy(.prohibited)
        let args = CommandLine.arguments
        if args.count == 4 && args[1] == "diff" {
            try compare(Array(args.suffix(2)))
            return
        }
        var model = [CChar](repeating: 0, count: 128)
        var length = model.count
        guard args.count == 3, let pid = Int32(args[1]),
              sysctlbyname("hw.model", &model, &length, nil, 0) == 0,
              String(cString: model).hasPrefix("VirtualMac"),
              CGPreflightScreenCaptureAccess(), CGPreflightPostEventAccess(),
              let app = NSRunningApplication(processIdentifier: pid),
              let binary = app.executableURL?.lastPathComponent,
              ["inbox-rune", "inbox-gpui"].contains(binary) else { exit(2) }
        func front() -> Bool {
            !app.isTerminated && NSWorkspace.shared.frontmostApplication?.processIdentifier == pid
        }
        guard front() else { exit(3) }
        let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        let windows = content.windows.filter {
            $0.owningApplication?.processID == pid && $0.windowLayer == 0 &&
                $0.frame.width >= 400 && $0.frame.height >= 250
        }
        guard windows.count == 1, let window = windows.first else { exit(4) }
        let config = SCStreamConfiguration()
        config.width = Int(window.frame.width)
        config.height = Int(window.frame.height)
        config.showsCursor = false
        config.ignoreShadowsSingleWindow = true
        let image = try await SCScreenshotManager.captureImage(
            contentFilter: SCContentFilter(desktopIndependentWindow: window), configuration: config)
        guard front() else { exit(5) }
        if args[2] == "capture" {
            guard let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])
            else { exit(6) }
            FileHandle.standardOutput.write(png)
            return
        }

        // Row-name centers from the two guest calibration captures. Only the space above these rows matters.
        let gpui = binary == "inbox-gpui"
        let expectedWidth: CGFloat = gpui ? 1240 : 1200
        guard window.frame.width == expectedWidth, window.frame.height >= 400,
              let index = ["Kai Chen", "Nora Bell", "Amir Hassan"].firstIndex(of: args[2])
        else { exit(7) }
        let x: CGFloat = 98
        let y = CGFloat((gpui ? 204 : 172) + 64 * index)
        let point = CGPoint(x: window.frame.minX + x, y: window.frame.minY + y)
        let park = CGPoint(x: window.frame.midX, y: window.frame.minY + 38)
        for (type, location) in [(CGEventType.mouseMoved, point), (.leftMouseDown, point),
                                 (.leftMouseUp, point), (.mouseMoved, park)] {
            guard front(), window.frame.contains(location),
                  let event = CGEvent(mouseEventSource: nil, mouseType: type,
                                      mouseCursorPosition: location, mouseButton: .left)
            else { exit(9) }
            event.setIntegerValueField(.mouseEventClickState, value: 1)
            event.post(tap: .cghidEventTap)
            try await Task.sleep(nanoseconds: 50_000_000)
        }
        guard front() else { exit(10) }
        try emit(["x": x, "y": y])
    }
}
