// Built together with marker.swift using -D PIXEL. Only aggregate patch
// differences leave the observer. Keep sampling after crossing the old gate.
import Foundation

final class PixelTrace {
    private var reference = [SIMD3<Int>]()
    private var baseline = [Int]()
    private var samples = [[Int]]()
    private var reached: Int64?

    func arm() {
        guard reference.count == 85, !baseline.isEmpty else { exit(5) }
        samples = [baseline]
        reached = nil
    }

    func record(_ base: UnsafeRawPointer, pitch: Int, point: CGPoint, green: Bool,
                posted: Int64?, display: Int64, target: Bool) -> Bool {
        var pixels = [SIMD3<Int>]()
        var low = SIMD3<Int>(repeating: 255)
        var high = SIMD3<Int>(repeating: 0)
        for dy in stride(from: -8, through: 8, by: 4) {
            for dx in stride(from: -32, through: 32, by: 4) {
                let offset = (Int(point.y) + dy) * pitch + (Int(point.x) + dx) * 4
                let p = base.advanced(by: offset).assumingMemoryBound(to: UInt8.self)
                let rgb = SIMD3(Int(p[2]), Int(p[1]), Int(p[0]))
                low = pointwiseMin(low, rgb)
                high = pointwiseMax(high, rgb)
                pixels.append(rgb)
            }
        }
        var row = [Int(display), low.x, high.x, low.y, high.y, low.z, high.z]
        guard let posted else {
            reference = pixels
            baseline = target ? row : []
            return false
        }

        var changed = 0
        var directed = 0
        for (old, new) in zip(reference, pixels) {
            if old != new { changed += 1 }
            let delta = max(old.x - new.x, new.y - old.y, old.z - new.z)
            let reverse = max(new.x - old.x, old.y - new.y, new.z - old.z)
            if (green ? delta : reverse) >= 4 { directed += 1 }
        }
        row.append(contentsOf: [changed, directed])
        samples.append(row)
        if target && reached == nil { reached = display }
        guard let reached, display - reached >= 250_000, target else { return false }
        guard let data = try? JSONSerialization.data(withJSONObject: samples),
              let records = String(data: data, encoding: .utf8) else { exit(6) }
        emit("trace \(posted) \(records)")
        return true
    }
}
