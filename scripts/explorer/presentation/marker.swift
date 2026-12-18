// Dedicated macOS guest only. No pixels leave the callback.
import AppKit
import ScreenCaptureKit
import QuartzCore

func emit(_ result: String) {
    print(result)
    fflush(stdout)
}

func requireGuest() {
    var model = [CChar](repeating: 0, count: 128)
    var size = model.count
    guard sysctlbyname("hw.model", &model, &size, nil, 0) == 0,
          String(cString: model).hasPrefix("VirtualMac"),
          CGPreflightScreenCaptureAccess(), CGPreflightPostEventAccess() else { exit(2) }
}

final class Marker: NSObject, SCStreamOutput, @unchecked Sendable {
    #if PIXEL
    let trace = PixelTrace()
    #endif
    var ready = false
    var point: CGPoint?
    var green = false
    var posted: Int64?
    var timebase = mach_timebase_info_data_t()

    override init() {
        super.init()
        mach_timebase_info(&timebase)
    }

    // A virtual display can stop compositing even after the Metal scene changes.
    // Start only after idle counters have been read, before the first input.
    var ticker: DispatchSourceTimer?

    @MainActor
    func startTicker() {
        let panel = NSPanel(contentRect: CGRect(x: 2, y: 2, width: 4, height: 4),
                            styleMask: [.borderless, .nonactivatingPanel],
                            backing: .buffered, defer: false)
        panel.hidesOnDeactivate = false
        panel.hasShadow = false
        panel.ignoresMouseEvents = true
        panel.level = .floating
        panel.orderFrontRegardless()
        let timer = DispatchSource.makeTimerSource(queue: .main)
        timer.schedule(deadline: .now(), repeating: .milliseconds(16))
        var light = false
        timer.setEventHandler {
            light.toggle()
            panel.backgroundColor = light ? .white : .black
            panel.display()
        }
        ticker = timer
        timer.resume()
    }

    // Check the uppermost regular window at the patch before posting each event.
    func click(_ pid: Int32, setupOffset: CGFloat? = nil) {
        let point = self.point.map { CGPoint(x: $0.x, y: $0.y + (setupOffset ?? 0)) }
        guard posted == nil, let point,
              NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
              let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                                        kCGNullWindowID) as? [[String: Any]],
              let owner = windows.first(where: { window in
                  guard window[kCGWindowLayer as String] as? Int == 0, let bounds = window[kCGWindowBounds as String] as? [String: Any],
                        let rect = CGRect(dictionaryRepresentation: bounds as CFDictionary)
                  else { return false }
                  return rect.contains(point)
              }), (owner[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value == pid,
              let down = CGEvent(mouseEventSource: nil, mouseType: .leftMouseDown,
                                 mouseCursorPosition: point, mouseButton: .left),
              let up = CGEvent(mouseEventSource: nil, mouseType: .leftMouseUp,
                               mouseCursorPosition: point, mouseButton: .left) else {
            emit("unsafe click expected \(pid) front \(NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0) patch \(String(describing: self.point))")
            exit(3)
        }
        #if PIXEL
        if setupOffset != nil {
            down.post(tap: .cghidEventTap)
            up.post(tap: .cghidEventTap)
            emit("setup")
            return
        }
        trace.arm()
        #endif
        green.toggle()
        posted = Int64(CACurrentMediaTime() * 1e6)
        down.post(tap: .cghidEventTap)
        up.post(tap: .cghidEventTap)
        #if PICK
        emit("posted")
        #endif
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer,
                of type: SCStreamOutputType) {
        #if !PIXEL
        guard point == nil || posted != nil else { return }
        #endif
        guard let image = sample.imageBuffer,
              let info = (CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
                as? [[SCStreamFrameInfo: Any]])?.first,
              info[.status] as? Int == SCFrameStatus.complete.rawValue,
              let tick = (info[.displayTime] as? NSNumber)?.uint64Value else { return }
        let us = Int64(Double(tick) * Double(timebase.numer) / Double(timebase.denom) / 1000)
        if let posted, us <= posted { return }
        CVPixelBufferLockBaseAddress(image, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(image, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(image) else { return }
        let pitch = CVPixelBufferGetBytesPerRow(image)
        let width = CVPixelBufferGetWidth(image)
        let height = CVPixelBufferGetHeight(image)
        func patch(_ x: Int, _ y: Int) -> Bool {
            for dy in stride(from: -8, through: 8, by: 4) {
                for dx in stride(from: -32, through: 32, by: 4) {
                    let p = base.advanced(by: (y+dy)*pitch + (x+dx)*4).assumingMemoryBound(to: UInt8.self)
                    if green {
                        if p[0] > 90 || p[1] < 200 || p[2] > 90 { return false }
                    } else if p[0] < 190 || p[1] > 90 || p[2] < 190 { return false }
                }
            }
            return true
        }
        #if PIXEL
        if let point {
            if trace.record(base, pitch: pitch, point: point, green: green, posted: posted,
                            display: us, target: patch(Int(point.x), Int(point.y))) {
                self.posted = nil
            }
            return
        }
        #else
        if let point, let posted {
            guard patch(Int(point.x), Int(point.y)) else { return }
            emit("click \(posted) \(us)")
            self.posted = nil
            return
        }
        #endif
        for y in stride(from: 12, to: height-12, by: 8) {
            let x = width / 2
            if patch(x, y) && y + 16 < height && patch(x, y + 8) {
                guard ready else { emit("marker already visible"); exit(4) }
                point = CGPoint(x: x, y: y + 8)
                emit("marker \(us) \(x) \(y + 8)")
                return
            }
        }
        if !ready {
            ready = true
            emit("ready")
        }
    }
}

@main struct Main {
    static func main() async throws {
        requireGuest()
        NSApplication.shared.setActivationPolicy(.prohibited)
        // Keep the observer responsive while the measured app owns the window.
        let activity = ProcessInfo.processInfo.beginActivity(options: .userInitiated, reason: "Measure screen changes")
        defer { ProcessInfo.processInfo.endActivity(activity) }
        let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        guard content.displays.count == 1, let display = content.displays.first,
              display.frame == CGRect(x: 0, y: 0, width: 1280, height: 720) else { exit(2) }
        let config = SCStreamConfiguration()
        config.width = 1280
        config.height = 720
        config.pixelFormat = kCVPixelFormatType_32BGRA
        config.minimumFrameInterval = CMTime(value: 1, timescale: 120)
        config.showsCursor = false
        let probe = Marker()
        let stream = SCStream(filter: SCContentFilter(display: display, excludingWindows: []),
                              configuration: config, delegate: nil)
        try stream.addStreamOutput(probe, type: .screen, sampleHandlerQueue: .main)
        try await stream.startCapture()
        await Task.detached {
            #if PICK
            var setup: [CGFloat] = [48, 0]
            #endif
            while let line = readLine(), let pid = Int32(line) {
                if probe.ticker == nil {
                    await probe.startTicker()
                    try? await Task.sleep(nanoseconds: 300_000_000)
                }
                #if PICK
                let offset = setup.isEmpty ? nil : setup.removeFirst()
                await MainActor.run { probe.click(pid, setupOffset: offset) }
                #else
                await MainActor.run { probe.click(pid) }
                #endif
            }
        }.value
        try await stream.stopCapture()
    }
}
