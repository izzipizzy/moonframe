import AppKit
import ScreenCaptureKit
import QuartzCore

final class Frames: NSObject, SCStreamOutput, @unchecked Sendable {
    var times = [Int64]()
    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer,
                of type: SCStreamOutputType) {
        guard let info = (CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
            as? [[SCStreamFrameInfo: Any]])?.first,
            info[.status] as? Int == SCFrameStatus.complete.rawValue else { return }
        times.append(Int64(CACurrentMediaTime() * 1e6))
    }
}

@main struct Access {
    @MainActor static func main() async throws {
        NSApplication.shared.setActivationPolicy(.prohibited)
        var model = [CChar](repeating: 0, count: 128)
        var size = model.count
        guard sysctlbyname("hw.model", &model, &size, nil, 0) == 0,
              String(cString: model).hasPrefix("VirtualMac"), CGPreflightScreenCaptureAccess(),
              let pid = Int32(CommandLine.arguments[1]),
              NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { exit(2) }
        let list = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        guard let window = list.windows.filter({ $0.owningApplication?.processID == pid })
            .max(by: { $0.frame.width < $1.frame.width }) else { exit(3) }
        let config = SCStreamConfiguration()
        config.showsCursor = false
        config.width = 64
        config.height = 64
        config.minimumFrameInterval = CMTime(value: 1, timescale: 120)
        let stream = SCStream(filter: SCContentFilter(desktopIndependentWindow: window),
                              configuration: config, delegate: nil)
        let frames = Frames()
        try stream.addStreamOutput(frames, type: .screen, sampleHandlerQueue: .main)
        try await stream.startCapture()
        try await Task.sleep(nanoseconds: 500_000_000)
        print("ready")
        fflush(stdout)
        _ = await Task.detached { readLine() }.value
        try await stream.stopCapture()
        print(frames.times)
    }
}
