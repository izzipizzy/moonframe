import Foundation

/// One named slot, parsed once. Binding never interprets the supplied value.
nonisolated public struct MoonText: Codable, Sendable, Equatable {
    private let parts: [String]

    public init(_ pattern: String, slot: String) {
        parts = pattern.components(separatedBy: "{\(slot)}")
    }

    public var isIdentity: Bool { parts.count == 2 && parts[0].isEmpty && parts[1].isEmpty }

    public func bind(_ value: String) -> String {
        if isIdentity { return value }
        if parts.count == 1 { return parts[0] }
        return parts.joined(separator: value)
    }
}
