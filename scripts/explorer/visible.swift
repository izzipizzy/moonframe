// macOS VM benchmark. Supply the disclosure point and a rectangle containing
// ONLY names of several child rows, in points, starting with the folder closed.
// swiftc visible.swift -o visible -parse-as-library
import AppKit
import ScreenCaptureKit
import QuartzCore

final class Probe: NSObject, SCStreamOutput, @unchecked Sendable {
    let region: CGRect
    let target: CGRect
    let peer: CGRect?
    let button: CGPoint
    let ready = DispatchSemaphore(value: 0)
    private var postedUs: Int64 = 0
    private var start: Double?
    private var background: [UInt8] = []
    private var timebase = mach_timebase_info_data_t()
    private var opening = true
    private var count = 0
    private let runs: Int
    init(_ args: [Double]) {
        button = CGPoint(x: args[0], y: args[1])
        let box = CGRect(x: args[2], y: args[3], width: args[4], height: args[5])
        target = box
        if args.count == 9 {
            let other = CGRect(origin: CGPoint(x: args[7], y: args[8]), size: box.size)
            peer = other
            region = box.union(other)
        } else {
            peer = nil
            region = box
        }
        runs = Int(args[6])
        super.init()
        mach_timebase_info(&timebase)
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
        let pts = sample.presentationTimeStamp.seconds
        let ticks = (meta[.displayTime] as? NSNumber)?.uint64Value
        let displayed = ticks.map { Double($0) * Double(timebase.numer) / Double(timebase.denom) / 1e9 }
        let t = peer == nil ? pts : (displayed ?? 0)
        CVPixelBufferLockBaseAddress(pixels, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(pixels, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(pixels) else { return }
        let width = CVPixelBufferGetWidth(pixels)
        let height = CVPixelBufferGetHeight(pixels)
        let stride = CVPixelBufferGetBytesPerRow(pixels)
        var green = [UInt8]()
        green.reserveCapacity(width * height)
        func append(_ rect: CGRect) -> Bool {
            let x0 = Int((rect.minX - region.minX) * 2)
            let y0 = Int((rect.minY - region.minY) * 2)
            let x1 = x0 + Int(rect.width * 2)
            let y1 = y0 + Int(rect.height * 2)
            guard x0 >= 0, y0 >= 0, x1 <= width, y1 <= height else { return false }
            for y in y0..<y1 {
                let line = base.advanced(by: y * stride).assumingMemoryBound(to: UInt8.self)
                for x in x0..<x1 { green.append(line[x * 4 + 1]) }
            }
            return true
        }
        guard append(target) else { return }
        let area = green.count
        if let peer, !append(peer) { return }
        if background.isEmpty {
            background = green
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { self.click() }
            return
        }
        guard let start, t >= start, background.count == green.count else { return }
        func ink(_ range: Range<Int>) -> Double {
            var changed = 0
            for i in range where abs(Int(green[i]) - Int(background[i])) > 80 { changed += 1 }
            return Double(changed) / Double(area)
        }
        let fraction = ink(0..<area)
        let other = ink(area..<green.count)
        if other >= 0.003 {
            print("unexpected change to the peer window")
            exit(1)
        }
        // More than 3% ink on a previously empty background. Collapse must
        // restore the blank rows before the next expansion is attempted.
        guard opening ? fraction > 0.03 : fraction < 0.003 else { return }
        self.start = nil
        if opening {
            count += 1
            if peer == nil {
                print(String(format: "%d %.2f ms (%.1f%% ink) posted_us=%lld", count, (t - start)*1000, fraction*100, postedUs))
            } else {
                print(String(format: "pair %d %lld %.0f %.0f %.0f %.5f %.5f", count, postedUs,
                    start*1e6, t*1e6, pts*1e6, fraction, other))
            }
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
        guard [7,9].contains(args.count), CommandLine.arguments.count == args.count+1,
              args.allSatisfy({ $0.isFinite && abs($0) <= 16384 }),
              (1...16384).contains(args[4]), (1...16384).contains(args[5]),
              (1...1000).contains(args[6]), args[6].rounded() == args[6] else {
            print("visible clickX clickY left top width height repetitions [peerLeft peerTop]")
            exit(2)
        }
        let probe = Probe(args)
        let available = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        guard let display = available.displays.first else { exit(2) }
        if let peer = probe.peer {
            guard !peer.intersects(probe.target), display.frame.contains(probe.region),
                  display.frame.contains(probe.button) else { exit(2) }
        }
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
