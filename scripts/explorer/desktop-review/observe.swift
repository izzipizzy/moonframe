// Exercise only the synthetic review example in the reserved macOS guest.
import AppKit
import Carbon
import ScreenCaptureKit

@main struct Observe {
    @MainActor static func main() async throws {
        NSApplication.shared.setActivationPolicy(.prohibited)
        let args = CommandLine.arguments
        var model = [CChar](repeating: 0, count: 128)
        var length = model.count
        guard args.count == 3, let pid = Int32(args[1]),
              sysctlbyname("hw.model", &model, &length, nil, 0) == 0,
              String(cString: model).hasPrefix("VirtualMac"),
              CGPreflightScreenCaptureAccess(), CGPreflightPostEventAccess(),
              let app = NSRunningApplication(processIdentifier: pid),
              let binary = app.executableURL?.lastPathComponent,
              ["cairn-rune", "cairn-gpui"].contains(binary) else { exit(2) }
        func front() -> Bool {
            !app.isTerminated && NSWorkspace.shared.frontmostApplication?.processIdentifier == pid
        }
        guard front() else { exit(3) }
        if args[2] == "capture" {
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
            guard front(), let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])
            else { exit(5) }
            FileHandle.standardOutput.write(png)
            return
        }
        let source = TISCopyCurrentKeyboardInputSource().takeRetainedValue()
        guard let prop = TISGetInputSourceProperty(source, kTISPropertyInputSourceID),
              Unmanaged<CFString>.fromOpaque(prop).takeUnretainedValue() as String == "com.apple.keylayout.US"
        else { exit(6) }
        let keys: [String: [Int]] = [
            "open": [kVK_ANSI_P], "exp": [kVK_ANSI_E, kVK_ANSI_X, kVK_ANSI_P],
            "o": [kVK_ANSI_O], "rt": [kVK_ANSI_R, kVK_ANSI_T], "s": [kVK_ANSI_S]
        ]
        guard let codes = keys[args[2]] else { exit(7) }
        for key in codes {
            for down in [true, false] {
                guard front(), let event = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(key), keyDown: down)
                else { exit(8) }
                event.flags = args[2] == "open" ? [.maskCommand, .maskShift] : []
                event.post(tap: .cghidEventTap)
            }
            try await Task.sleep(nanoseconds: 65_000_000)
        }
        guard front() else { exit(9) }
    }
}
