// Standalone macOS diagnostic. No app, event source, window or capture session.
import ApplicationServices
import CoreVideo
import Foundation
import os

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data("\(message)\n".utf8))
    exit(1)
}

func activeDisplays() -> [CGDirectDisplayID] {
    var count: UInt32 = 0
    guard CGGetActiveDisplayList(0, nil, &count) == .success, count > 0 else {
        fail("No active display")
    }
    var ids = [CGDirectDisplayID](repeating: 0, count: Int(count))
    guard CGGetActiveDisplayList(count, &ids, &count) == .success, count == ids.count else {
        fail("Display list changed")
    }
    return ids.sorted()
}

struct Sample {
    let entry: UInt64
    let now: CVTimeStamp
    let target: CVTimeStamp
}

struct Buffer {
    var samples: [Sample] = []
    let limit: Int

    init(seconds: Int) {
        limit = 1024 * (seconds + 1)
        samples.reserveCapacity(limit)
    }
}

struct Probe {
    let id: CGDirectDisplayID
    let link: CVDisplayLink
    let buffer: OSAllocatedUnfairLock<Buffer>

    init(id: CGDirectDisplayID, seconds: Int) {
        self.id = id
        var created: CVDisplayLink?
        guard CVDisplayLinkCreateWithCGDisplay(id, &created) == kCVReturnSuccess,
              let created else { fail("Cannot create link for \(id)") }
        link = created
        buffer = OSAllocatedUnfairLock(initialState: Buffer(seconds: seconds))
        let status = CVDisplayLinkSetOutputHandler(link) { [buffer] _, now, target, _, _ in
            let sample = Sample(entry: mach_absolute_time(), now: now.pointee, target: target.pointee)
            buffer.withLock {
                if $0.samples.count < $0.limit { $0.samples.append(sample) }
            }
            return kCVReturnSuccess
        }
        guard status == kCVReturnSuccess else { fail("Cannot install handler for \(id)") }
    }

    func start() {
        guard CVDisplayLinkStart(link) == kCVReturnSuccess else { fail("Cannot start \(id)") }
    }

    func stop() -> [Sample] {
        guard CVDisplayLinkStop(link) == kCVReturnSuccess,
              CVDisplayLinkGetCurrentCGDisplay(link) == id else { fail("Lost display \(id)") }
        return buffer.withLock { [id] data in
            guard data.samples.count >= 2, data.samples.count < data.limit else {
                fail("Missing samples or buffer full on \(id)")
            }
            return data.samples
        }
    }
}

let ids = activeDisplays()
if CommandLine.arguments.dropFirst() == ["--preflight"] {
    print("screen=\(CGPreflightScreenCaptureAccess()) post=\(CGPreflightPostEventAccess()) ax=\(AXIsProcessTrusted())")
    for id in ids {
        let hz = CGDisplayCopyDisplayMode(id)?.refreshRate ?? 0
        print("display=\(id) builtin=\(CGDisplayIsBuiltin(id)) asleep=\(CGDisplayIsAsleep(id)) mode_hz=\(hz)")
    }
    exit(0)
}
guard CommandLine.arguments.count == 2, let seconds = Int(CommandLine.arguments[1]),
      (1...120).contains(seconds) else { fail("Usage: display --preflight | SECONDS (1...120)") }

var clock = mach_timebase_info_data_t()
guard mach_timebase_info(&clock) == KERN_SUCCESS else { fail("No Mach timebase") }
let probes = ids.map { Probe(id: $0, seconds: seconds) }
let before = mach_absolute_time()
let epoch = Int64(Date().timeIntervalSince1970 * 1e6)
let after = mach_absolute_time()
let origin = before + (after - before) / 2
for probe in probes { probe.start() }
Thread.sleep(forTimeInterval: Double(seconds))
let results = probes.map { $0.stop() }
let end = mach_absolute_time()
guard activeDisplays() == ids else { fail("Active displays changed") }

print("display,builtin,index,count,displays,numer,denom,epoch_us,origin,end," +
      "entry,now,now_flags,target,target_flags,video,scale,period,rate")
for (id, samples) in zip(ids, results) {
    let builtin = CGDisplayIsBuiltin(id)
    let prefix = "\(samples.count),\(ids.count),\(clock.numer),\(clock.denom),\(epoch),\(origin),\(end)"
    for (i, sample) in samples.enumerated() {
        let t = sample.target
        print("\(id),\(builtin),\(i),\(prefix),\(sample.entry),\(sample.now.hostTime),\(sample.now.flags)," +
              "\(t.hostTime),\(t.flags),\(t.videoTime),\(t.videoTimeScale),\(t.videoRefreshPeriod),\(t.rateScalar)")
    }
}
