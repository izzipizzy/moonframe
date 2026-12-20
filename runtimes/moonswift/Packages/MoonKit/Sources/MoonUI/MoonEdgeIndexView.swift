#if os(iOS)
import MoonKit
import UIKit

/// Lightweight pure-UIKit edge index strip (`ui.list { edge = true }`) drawn
/// with bare `CALayer` dots and recycled `UILabel` letters. Drives
/// `UITableView.setContentOffset` directly with zero SwiftUI overhead.
@MainActor
final class MoonEdgeIndexView: UIView {
    struct Target: Equatable {
        let section: Int
        let row: Int? // nil = section header
    }

    struct SectionSpec: Equatable {
        let sectionIndex: Int
        let letter: String
        let dotColors: [String]
    }

    private struct Entry: Equatable {
        let target: Target
        let letter: String?
        let color: String?
    }

    static let stripWidth: CGFloat = 18
    private static let letterHeight: CGFloat = 15
    private static let dotHeight: CGFloat = 8

    var onJump: ((Target) -> Void)?

    private var specs: [SectionSpec] = []
    private var entries: [Entry] = []
    private var letterLabels: [UILabel] = []
    private var dotLayers: [CALayer] = []
    private var activeLetters = 0
    private var activeDots = 0
    private var lastTouched: Target?
    private var sheet = Stylesheet()
    private var cache: MoonRenderCache?
    private let feedback = UISelectionFeedbackGenerator()
    private var lastLayoutHeight: CGFloat = -1
    private var contentTopY: CGFloat = 0

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .clear
        isOpaque = false
        isAccessibilityElement = false
        accessibilityElementsHidden = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func update(specs: [SectionSpec], sheet: Stylesheet, cache: MoonRenderCache) {
        let changed = self.specs != specs || self.sheet != sheet
        self.specs = specs
        self.sheet = sheet
        self.cache = cache
        isHidden = specs.isEmpty
        if changed {
            lastLayoutHeight = -1
            setNeedsLayout()
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let availH = bounds.height
        guard availH > 0, !specs.isEmpty else { return }
        if abs(availH - lastLayoutHeight) < 0.5 && !entries.isEmpty { return }
        lastLayoutHeight = availH
        rebuildLayout(height: availH)
    }

    private func rebuildLayout(height: CGFloat) {
        let capacity = Self.capacity(partsCount: specs.count, height: height)
        entries = Self.buildEntries(specs, capacity: capacity)

        let totalHeight = entries.reduce(CGFloat(0)) { $0 + ($1.letter == nil ? Self.dotHeight : Self.letterHeight) }
        contentTopY = max(0, (height - totalHeight) / 2)

        let letterFont = UIFont.systemFont(ofSize: 11, weight: .semibold)
        let tint = tintColor ?? UIColor.tintColor

        CATransaction.begin()
        CATransaction.setDisableActions(true)

        var y = contentTopY
        var letterIdx = 0
        var dotIdx = 0

        for entry in entries {
            if let letter = entry.letter {
                while letterLabels.count <= letterIdx {
                    let label = UILabel()
                    label.font = letterFont
                    label.textAlignment = .center
                    label.isUserInteractionEnabled = false
                    addSubview(label)
                    letterLabels.append(label)
                }
                let label = letterLabels[letterIdx]
                label.isHidden = false
                label.text = letter
                label.textColor = tint
                label.frame = CGRect(x: 0, y: y, width: bounds.width, height: Self.letterHeight)
                letterIdx += 1
                y += Self.letterHeight
            } else {
                while dotLayers.count <= dotIdx {
                    let dot = CALayer()
                    dot.cornerRadius = 2.5
                    layer.addSublayer(dot)
                    dotLayers.append(dot)
                }
                let dot = dotLayers[dotIdx]
                dot.isHidden = false
                let color = cache?.color(entry.color, sheet: sheet) ?? UIColor.secondaryLabel
                dot.backgroundColor = color.cgColor
                dot.frame = CGRect(x: (bounds.width - 5) / 2, y: y + (Self.dotHeight - 5) / 2, width: 5, height: 5)
                dotIdx += 1
                y += Self.dotHeight
            }
        }

        if activeLetters > letterIdx {
            for i in letterIdx..<activeLetters { letterLabels[i].isHidden = true }
        }
        activeLetters = letterIdx

        if activeDots > dotIdx {
            for i in dotIdx..<activeDots { dotLayers[i].isHidden = true }
        }
        activeDots = dotIdx

        CATransaction.commit()
    }

    private static func capacity(partsCount: Int, height: CGFloat) -> Int {
        let letters = CGFloat(partsCount)
        let dots = (height - letters * letterHeight) / dotHeight
        return partsCount + max(Int(dots), 0)
    }

    private static func buildEntries(_ specs: [SectionSpec], capacity: Int) -> [Entry] {
        let totalRows = specs.reduce(0) { $0 + $1.dotColors.count }
        let room = max(capacity - specs.count, 0)
        var result: [Entry] = []
        result.reserveCapacity(min(capacity, specs.count + totalRows))
        for spec in specs {
            result.append(Entry(target: Target(section: spec.sectionIndex, row: nil), letter: spec.letter, color: nil))
            guard !spec.dotColors.isEmpty else { continue }
            if totalRows <= room {
                for (rowIdx, color) in spec.dotColors.enumerated() {
                    result.append(Entry(target: Target(section: spec.sectionIndex, row: rowIdx), letter: nil, color: color))
                }
            } else {
                let share = min(spec.dotColors.count, max(1, room * spec.dotColors.count / max(totalRows, 1)))
                for k in 0..<share {
                    let rowIdx = k * spec.dotColors.count / share
                    let color = spec.dotColors[rowIdx]
                    result.append(Entry(target: Target(section: spec.sectionIndex, row: rowIdx), letter: nil, color: color))
                }
            }
        }
        return result
    }

    // MARK: - Touch Handling

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        feedback.prepare()
        if let point = touches.first?.location(in: self) { handleTouch(at: point.y) }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let point = touches.first?.location(in: self) { handleTouch(at: point.y) }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        lastTouched = nil
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        lastTouched = nil
    }

    private func handleTouch(at y: CGFloat) {
        guard !entries.isEmpty else { return }
        var top = contentTopY
        for (idx, entry) in entries.enumerated() {
            let h = entry.letter == nil ? Self.dotHeight : Self.letterHeight
            if y < top + h || idx == entries.count - 1 {
                guard lastTouched != entry.target else { return }
                lastTouched = entry.target
                feedback.selectionChanged()
                onJump?(entry.target)
                return
            }
            top += h
        }
    }
}
#endif
