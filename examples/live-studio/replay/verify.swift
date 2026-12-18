// Read offscreen Rune frames only. Regions use screen coordinates at 1x.
import CryptoKit
import Foundation
import ImageIO
import Vision

struct Line: Encodable {
    let text: String
    let x: Int
    let y: Int
}

struct Readback: Encodable {
    let name: String
    let lines: [Line]
    let regions: [String: String]
}

enum Failure: Error { case frame, region }

func read(_ path: String) throws -> Readback {
    let url = URL(fileURLWithPath: path)
    guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
          let image = CGImageSourceCreateImageAtIndex(source, 0, nil),
          image.width == 1280, image.height == 840 else { throw Failure.frame }

    func digest(_ x: Int, _ y: Int, _ w: Int, _ h: Int) throws -> String {
        let rect = CGRect(x: x, y: y, width: w, height: h)
        guard let crop = image.cropping(to: rect),
              let context = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8,
                                      bytesPerRow: w * 4, space: CGColorSpaceCreateDeviceRGB(),
                                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue),
              let bytes = context.data else { throw Failure.region }
        context.draw(crop, in: CGRect(origin: .zero, size: rect.size))
        return SHA256.hash(data: Data(bytes: bytes, count: w * h * 4))
            .map { String(format: "%02x", $0) }.joined()
    }

    let request = VNRecognizeTextRequest()
    request.recognitionLevel = .accurate
    request.recognitionLanguages = ["en-US"]
    request.usesLanguageCorrection = false
    try VNImageRequestHandler(cgImage: image, options: [:]).perform([request])
    let lines = (request.results ?? []).compactMap { result -> Line? in
        guard let first = result.topCandidates(1).first else { return nil }
        let box = result.boundingBox
        return Line(text: first.string, x: Int(box.midX * 1280), y: Int((1 - box.midY) * 840))
    }
    return try Readback(name: url.deletingPathExtension().lastPathComponent, lines: lines, regions: [
        "reader": digest(5, 548, 225, 115),
        "draft": digest(12, 669, 213, 60),
        "rows": digest(5, 144, 227, 392),
    ])
}

let encoder = JSONEncoder()
encoder.outputFormatting = [.sortedKeys]
for path in CommandLine.arguments.dropFirst() {
    let result = try autoreleasepool { try read(path) }
    print(String(decoding: try encoder.encode(result), as: UTF8.self))
}
