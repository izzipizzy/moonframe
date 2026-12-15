// macOS VM benchmark. Supply the disclosure point and a rectangle containing
// ONLY names of several child rows, in points, starting with the folder closed.
// swiftc visible.swift -o visible -parse-as-library
import AppKit
import ScreenCaptureKit
import QuartzCore

final class Probe: NSObject, SCStreamOutput, @unchecked Sendable {
    let region: CGRect
    let button: CGPoint
    let ready = DispatchSemaphore(value: 0)
    private var postedUs: Int64 = 0
    private var start: Double?
    private var background: [UInt8] = []
    private var opening = true
    private var count = 0
    private let runs: Int
    init(_ args: [Double]) {
        button = CGPoint(x: args[0], y: args[1])
        region = CGRect(x: args[2], y: args[3], width: args[4], height: args[5])
        runs = Int(args[6])
    }

    func waitForSamples() -> Bool {
        ready.wait(timeout: .now() + Double(runs) * 4 + 4) == .success
    }

    func click() {
        let source = CGEventSource(stateID: .hidSystemState)
        let down = CGEvent(mouseEventSource: source, mouseType: .leftMouseDown,
                           mouseCursorPosition: button, mouseButton: .left)
        let up = CGEvent(mouseEventSource: source, mouseType: .leftMouseUp,
                         mouseCursorPosition: button, mouseButton: .left)
        postedUs = Int64(Date().timeIntervalSince1970 * 1_000_000)
        start = CACurrentMediaTime()
        down?.post(tap: .cghidEventTap)
        up?.post(tap: .cghidEventTap)
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer,
                of type: SCStreamOutputType) {
        guard let pixels = sample.imageBuffer,
              let meta = (CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
                as? [[SCStreamFrameInfo: Any]])?.first,
              meta[.status] as? Int == SCFrameStatus.complete.rawValue else { return }
        let t = sample.presentationTimeStamp.seconds
        CVPixelBufferLockBaseAddress(pixels, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(pixels, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(pixels) else { return }
        let width = CVPixelBufferGetWidth(pixels)
        let height = CVPixelBufferGetHeight(pixels)
        let stride = CVPixelBufferGetBytesPerRow(pixels)
        var green = [UInt8]()
        green.reserveCapacity(width * height)
        for y in 0..<height {
            let line = base.advanced(by: y * stride).assumingMemoryBound(to: UInt8.self)
            for x in 0..<width { green.append(line[x * 4 + 1]) }
        }
        if background.isEmpty {
            background = green
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { self.click() }
            return
        }
        guard let start, t >= start, background.count == green.count else { return }
        var changed = 0
        for i in green.indices where abs(Int(green[i]) - Int(background[i])) > 80 { changed += 1 }
        let fraction = Double(changed) / Double(green.count)
        // More than 3% ink on a previously empty background. Collapse must
        // restore the blank rows before the next expansion is attempted.
        guard opening ? fraction > 0.03 : fraction < 0.003 else { return }
        self.start = nil
        if opening {
            count += 1
            print(String(format: "%d %.2f ms (%.1f%% ink) posted_us=%lld", count, (t - start)*1000, fraction*100, postedUs))
            fflush(stdout)
        } else if count == runs {
            ready.signal()
            return
        }
        opening.toggle()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.75) { self.click() }
    }
}

@main struct Visible {
    static func main() async throws {
        let args = CommandLine.arguments.dropFirst().compactMap { Double($0) }
        guard CommandLine.arguments.count == 8, args.count == 7, args.allSatisfy({ $0.isFinite }),
              (1...16384).contains(args[4]), (1...16384).contains(args[5]),
              (1...1000).contains(args[6]), args[6].rounded() == args[6] else {
            print("visible clickX clickY left top width height repetitions")
            exit(2)
        }
        let probe = Probe(args)
        let available = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        guard let display = available.displays.first else { exit(2) }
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
        let completed = await Task.detached {
            probe.waitForSamples()
        }.value
        try await stream.stopCapture()
        if !completed { print("no complete open/close cycle, check region and permissions"); exit(1) }
    }
}
