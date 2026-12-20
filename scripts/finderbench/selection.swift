// Run only in a dedicated macOS test VM. Posts real clicks to the front window.
// swiftc -parse-as-library selection.swift -o selection
import AppKit
import QuartzCore
import ScreenCaptureKit

final class Probe: NSObject, SCStreamOutput, @unchecked Sendable {
    let point: CGPoint
    let region: CGRect
    let runs: Int
    let done = DispatchSemaphore(value: 0)
    // Only the main dispatch queue accesses sample state.
    private var baseline: [UInt8] = []
    private var start: Double?
    private var selecting = true
    private var count = 0

    init(_ args: [Double]) {
        point = CGPoint(x: args[0], y: args[1])
        region = CGRect(x: args[2], y: args[3], width: args[4], height: args[5])
        runs = Int(args[6])
    }

    var reset: CGPoint { CGPoint(x: point.x, y: point.y + 40) }

    func waitForSamples() -> Bool {
        done.wait(timeout: .now() + Double(runs) * 4 + 4) == .success
    }

    private func click() {
        let source = CGEventSource(stateID: .hidSystemState)
        let target = selecting ? point : reset
        let down = CGEvent(mouseEventSource: source, mouseType: .leftMouseDown,
                           mouseCursorPosition: target, mouseButton: .left)
        let up = CGEvent(mouseEventSource: source, mouseType: .leftMouseUp,
                         mouseCursorPosition: target, mouseButton: .left)
        down?.flags = []
        up?.flags = []
        start = CACurrentMediaTime()
        down?.post(tap: .cghidEventTap)
        up?.post(tap: .cghidEventTap)
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer,
                of type: SCStreamOutputType) {
        guard let pixels = sample.imageBuffer,
              let info = (CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
                as? [[SCStreamFrameInfo: Any]])?.first,
              info[.status] as? Int == SCFrameStatus.complete.rawValue else { return }
        let time = sample.presentationTimeStamp.seconds
        CVPixelBufferLockBaseAddress(pixels, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(pixels, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(pixels) else { return }
        let width = CVPixelBufferGetWidth(pixels)
        let height = CVPixelBufferGetHeight(pixels)
        let stride = CVPixelBufferGetBytesPerRow(pixels)
        var green: [UInt8] = []
        green.reserveCapacity(width * height)
        for y in 0..<height {
            let line = base.advanced(by: y * stride).assumingMemoryBound(to: UInt8.self)
            for x in 0..<width { green.append(line[x * 4 + 1]) }
        }
        if baseline.isEmpty {
            baseline = green
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { self.click() }
            return
        }
        guard let start, time >= start, baseline.count == green.count else { return }
        var changed = 0
        for i in green.indices where abs(Int(green[i]) - Int(baseline[i])) > 45 { changed += 1 }
        let fraction = Double(changed) / Double(green.count)
        guard selecting ? fraction > 0.03 : fraction < 0.003 else { return }
        self.start = nil
        if selecting {
            count += 1
            print(String(format: "%d,%.2f,%.1f", count, (time - start) * 1000, fraction * 100))
            fflush(stdout)
        } else if count == runs {
            done.signal()
            return
        }
        selecting.toggle()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.55) { self.click() }
    }
}

@main struct Selection {
    static func main() async throws {
        let args = CommandLine.arguments.dropFirst().compactMap { Double($0) }
        guard args.count == 7, CommandLine.arguments.count == 8,
              args.allSatisfy({ $0.isFinite && abs($0) <= 16384 }),
              args[4] >= 1, args[5] >= 1, (1...1000).contains(args[6]), args[6].rounded() == args[6] else {
            print("selection clickX clickY left top width height repetitions")
            exit(2)
        }
        let probe = Probe(args)
        let available = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        guard let display = available.displays.first, display.frame.contains(probe.point),
              display.frame.contains(probe.reset), display.frame.contains(probe.region) else { exit(2) }
        let config = SCStreamConfiguration()
        config.sourceRect = probe.region
        config.width = Int(probe.region.width * 2)
        config.height = Int(probe.region.height * 2)
        config.pixelFormat = kCVPixelFormatType_32BGRA
        config.minimumFrameInterval = CMTime(value: 1, timescale: 120)
        config.showsCursor = false
        let stream = SCStream(filter: SCContentFilter(display: display, excludingWindows: []),
                              configuration: config, delegate: nil)
        try stream.addStreamOutput(probe, type: .screen, sampleHandlerQueue: .main)
        try await stream.startCapture()
        let completed = await Task.detached { probe.waitForSamples() }.value
        try await stream.stopCapture()
        if !completed { print("No complete cycle: check region and permissions"); exit(1) }
    }
}
