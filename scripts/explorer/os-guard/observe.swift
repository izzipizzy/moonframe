// Aggregate only the upper-left corner of the synthetic application's own
// window. A single-window filter excludes IME panels and all other windows.
import AppKit
import ScreenCaptureKit
import QuartzCore

final class Observer: NSObject, SCStreamOutput, @unchecked Sendable {
    let guardMode: Bool
    var timebase = mach_timebase_info_data_t()
    var previous = [UInt32]()
    var changes = [[Int64]]()
    var edges = [[Int]]()
    var frames = 0

    init(_ guardMode: Bool) {
        self.guardMode = guardMode
        super.init()
        mach_timebase_info(&timebase)
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer,
                of type: SCStreamOutputType) {
        guard let image = sample.imageBuffer,
              let info = (CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
                as? [[SCStreamFrameInfo: Any]])?.first,
              info[.status] as? Int == SCFrameStatus.complete.rawValue,
              let tick = (info[.displayTime] as? NSNumber)?.uint64Value,
              CVPixelBufferGetWidth(image) >= 180, CVPixelBufferGetHeight(image) >= 120 else { return }
        let display = Int64(Double(tick) * Double(timebase.numer) / Double(timebase.denom) / 1000)
        CVPixelBufferLockBaseAddress(image, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(image, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(image) else { return }
        let pitch = CVPixelBufferGetBytesPerRow(image)
        frames += 1
        if guardMode && frames != 1 { return }
        let w = 180, h = 120
        var diff = 0, left = w, top = h, right = 0, bottom = 0, longest = 0
        let initial = previous.isEmpty
        if initial { previous = [UInt32](repeating: 0, count: w * h) }
        for y in 0..<h {
            let row = base.advanced(by: pitch * y).assumingMemoryBound(to: UInt32.self)
            if guardMode {
                // Horizontal samples around x = 82 and an untouched point x = 172.
                // Run-length encode only the synthetic fixture color scan.
                let colors = [12, 75, 80, 81, 82, 83, 121, 172].map { Int(row[$0] & 0xffffff) }
                if edges.last.map({ Array($0.dropFirst()) }) != colors { edges.append([y] + colors) }
                continue
            }
            var run = 0
            for x in 0..<w {
                let pixel = row[x] & 0xffffff
                if previous[y*w+x] != pixel {
                    diff += 1
                    left = min(x, left)
                    right = max(x, right)
                    top = min(y, top)
                    bottom = max(y, bottom)
                    previous[y*w+x] = pixel
                    run += 1
                    longest = max(longest, run)
                } else { run = 0 }
            }
        }
        if !guardMode && (initial || diff > 0) {
            changes.append([display, Int64(diff), Int64(left), Int64(top), Int64(right), Int64(bottom), Int64(longest)])
        }
    }
}

@main struct Main {
    static func main() async throws {
        var model = [CChar](repeating: 0, count: 128)
        var length = model.count
        guard sysctlbyname("hw.model", &model, &length, nil, 0) == 0,
              String(cString: model).hasPrefix("VirtualMac"), CGPreflightScreenCaptureAccess(),
              CommandLine.arguments.count == 3, let pid = Int32(CommandLine.arguments[1]),
              NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { exit(2) }
        NSApplication.shared.setActivationPolicy(.prohibited)
        let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        let matches = content.windows.filter {
            $0.owningApplication?.processID == pid && $0.windowLayer == 0 && $0.frame.width >= 180 && $0.frame.height >= 120
        }
        guard matches.count == 1, let window = matches.first else { exit(3) }
        let config = SCStreamConfiguration()
        config.width = Int(window.frame.width)
        config.height = Int(window.frame.height)
        config.pixelFormat = kCVPixelFormatType_32BGRA
        config.showsCursor = false
        config.minimumFrameInterval = CMTime(value: 1, timescale: 60)
        if #available(macOS 14.0, *) { config.ignoreShadowsSingleWindow = true }
        let observer = Observer(CommandLine.arguments[2] == "guard")
        let stream = SCStream(filter: SCContentFilter(desktopIndependentWindow: window),
                              configuration: config, delegate: nil)
        try stream.addStreamOutput(observer, type: .screen, sampleHandlerQueue: .main)
        try await stream.startCapture()
        let anchor = [Int64(CACurrentMediaTime()*1e6), Int64(Date().timeIntervalSince1970*1e6), Int64(CACurrentMediaTime()*1e6)]
        print("ready")
        fflush(stdout)
        _ = await Task.detached { readLine() }.value
        try await stream.stopCapture()
        let frame = window.frame
        let data: [String: Any] = ["anchor": anchor, "rect": [frame.minX, frame.minY, frame.width, frame.height],
                                    "changes": observer.changes, "edges": observer.edges, "frames": observer.frames]
        print(String(decoding: try JSONSerialization.data(withJSONObject: data), as: UTF8.self))
    }
}
