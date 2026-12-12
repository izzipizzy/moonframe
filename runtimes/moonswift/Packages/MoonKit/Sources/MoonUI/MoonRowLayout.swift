#if os(iOS)
import MoonKit
import UIKit

/// Flat, immutable layout produced for a native UIKit list row or section header.
/// Separated into bare boxes, shared CGImage bitmaps, and recycled UILabels so
/// `MoonFastCell` applies it with zero CoreGraphics backing stores.
struct RowLayout {
    struct PlacedBox {
        let frame: CGRect
        let background: CGColor?
        let border: CGColor?
        let borderWidth: CGFloat
        let radius: CGFloat
        let edges: String?
        let opacity: Float
    }

    struct PlacedImage {
        let frame: CGRect
        let image: CGImage
        let scale: CGFloat
        let opacity: Float
    }

    struct PlacedLabel {
        let frame: CGRect
        let text: String
        let font: UIFont
        let color: UIColor
        let lines: Int
        let alignment: NSTextAlignment
        let lineBreakMode: NSLineBreakMode
        let opacity: Float
        let identifier: String?
    }

    let size: CGSize
    let boxes: [PlacedBox]
    let images: [PlacedImage]
    let labels: [PlacedLabel]
}

/// Strict O(N) two-pass (single measure + single place) layout & eligibility
/// engine for fast UIKit list rows. Each node is styled and measured once.
@MainActor
enum MoonRowLayout {
    private static let fastKinds: Set<Node.Kind> = [.row, .column, .spacer, .text, .icon, .badge, .divider]

    /// Returns true if `rowNode` (which may be wrapped in a root `ui.link`) can
    /// be laid out and rendered natively with recycled `UILabel`s + bare `CALayer`s.
    static func canRenderNatively(_ rowNode: Node, sheet: Stylesheet, cache: MoonRenderCache) -> Bool {
        if let cached = cache.cachedEligibility(for: rowNode.digest) { return cached }
        let eligible = computeEligibility(rowNode, sheet: sheet)
        cache.setEligibility(eligible, for: rowNode.digest)
        return eligible
    }

    private static func computeEligibility(_ rowNode: Node, sheet: Stylesheet) -> Bool {
        if rowNode.props["badge"] != nil || rowNode.props["overlay"] != nil
            || rowNode.props["transition"] != nil || rowNode.props["scheme"] != nil
            || rowNode.props["sheet"] != nil || rowNode.props["cover"] != nil
            || rowNode.props["popover"] != nil || rowNode.props["alert"] != nil
            || rowNode.props["confirm"] != nil || rowNode.props["tooltip"] != nil {
            return false
        }
        if rowNode.kind == .link {
            if rowNode.children.isEmpty {
                return rowNode.string("icon") == nil
            }
            return rowNode.children.allSatisfy { isFastSubtree($0, isRoot: false, sheet: sheet) }
        }
        return isFastSubtree(rowNode, isRoot: true, sheet: sheet)
    }

    private static func isFastSubtree(_ node: Node, isRoot: Bool, sheet: Stylesheet) -> Bool {
        guard fastKinds.contains(node.kind) else { return false }
        if node.hasFloats { return false }
        if !node.props.isEmpty {
            if node.props["overlay"] != nil || node.props["rotate"] != nil || node.props["tooltip"] != nil
                || node.props["transition"] != nil || node.props["scheme"] != nil
                || node.props["sheet"] != nil || node.props["cover"] != nil
                || node.props["popover"] != nil || node.props["alert"] != nil
                || node.props["confirm"] != nil || node.props["appear"] != nil
                || node.props["disappear"] != nil {
                return false
            }
            if !isRoot && node.props["msg"] != nil { return false }
            if case .table(_, let inline)? = node.props["style"] {
                if inline["glass"] == .bool(true) || inline["shadow"] != nil { return false }
            }
            if node.props["glass"] == .bool(true) || node.props["shadow"] != nil { return false }
        }

        switch node.kind {
        case .row:
            if node.flag("wrap") { return false }
        case .column:
            if node.flag("scroll") { return false }
        case .text:
            if node.props["date"] != nil || node.flag("numeric") || node.flag("selectable") || node.flag("markdown") {
                return false
            }
        case .icon:
            if node.props["effect"] != nil || node.flag("spin") { return false }
            if node.string("name").flatMap(Icons.symbol) == nil { return false }
        default:
            break
        }
        return node.children.allSatisfy { isFastSubtree($0, isRoot: false, sheet: sheet) }
    }

    /// Computes or fetches the cached `RowLayout` for `rowNode` at `width`.
    static func layout(
        rowNode: Node, width: CGFloat, sheet: Stylesheet, cache: MoonRenderCache, hasAccessory: Bool
    ) -> RowLayout {
        let widthKey = Int((max(1, width) * 2).rounded())
        let key = MoonRenderCache.LayoutKey(digest: rowNode.digest, widthKey: widthKey, hasAccessory: hasAccessory)
        if let cached = cache.cachedLayout(for: key) { return cached }

        var builder = Builder(sheet: sheet, cache: cache)
        let inherited = Inherited(color: UIColor.label.resolvedColor(with: cache.traits), font: StyleRule())

        let measured: Measured
        if rowNode.kind == .link {
            if rowNode.children.count == 1 {
                measured = builder.measure(rowNode.children[0], maxWidth: width, inherited: inherited)
            } else if rowNode.children.isEmpty {
                let txt = Node(.fields(["type": .string("text"), "text": .string(rowNode.string("text") ?? "")]))
                measured = builder.measure(txt, maxWidth: width, inherited: inherited)
        } else {
            let col = Node(.table(array: [], fields: ["type": .string("column")]))
            let box = BoxSpec(
                fixedW: nil, fixedH: nil, margin: .zero, pad: .zero,
                bg: nil, border: nil, borderW: 0, radius: 0, edges: nil, opacity: 1, growsWide: false
            )
            measured = builder.measureColumnChildren(
                rowNode.children, maxWidth: width, box: box,
                stack: StackSpec(gap: 0, align: "start", justify: nil), inherited: inherited
            )
            _ = col
        }
        } else {
            measured = builder.measure(rowNode, maxWidth: width, inherited: inherited)
        }

        builder.place(measured, origin: .zero, offeredWidth: width, stretchWidth: true)
        let built = RowLayout(
            size: CGSize(width: width, height: measured.size.height),
            boxes: builder.boxes, images: builder.images, labels: builder.labels
        )
        cache.store(layout: built, for: key)
        return built
    }

    private struct Inherited {
        var color: UIColor
        var font: StyleRule
    }

    private struct BoxSpec {
        let fixedW: CGFloat?
        let fixedH: CGFloat?
        let margin: UIEdgeInsets
        let pad: UIEdgeInsets
        let bg: CGColor?
        let border: CGColor?
        let borderW: CGFloat
        let radius: CGFloat
        let edges: String?
        let opacity: Float
        let growsWide: Bool
    }

    private struct StackSpec {
        let gap: CGFloat
        let align: String
        let justify: String?
    }

    private indirect enum Payload {
        case spacer(min: CGFloat)
        case text(text: String, font: UIFont, color: UIColor, lines: Int, align: NSTextAlignment, id: String?)
        case badge(text: String, font: UIFont, color: UIColor, defaultPill: Bool, id: String?)
        case icon(bitmap: MoonRenderCache.CachedBitmap?)
        case tile(bitmap: MoonRenderCache.CachedBitmap)
        case divider
        case row(children: [Measured], childWidths: [CGFloat], gap: CGFloat, align: String, justify: String?)
        case column(children: [Measured], gap: CGFloat, align: String, justify: String?)
    }

    private struct Measured {
        let size: CGSize // outer size including margin
        let boxSize: CGSize // size inside margin (includes padding)
        let margin: UIEdgeInsets
        let pad: UIEdgeInsets
        let fixedW: CGFloat?
        let fixedH: CGFloat?
        let bg: CGColor?
        let border: CGColor?
        let borderWidth: CGFloat
        let radius: CGFloat
        let edges: String?
        let opacity: Float
        let growsWide: Bool
        let shrinkable: Bool
        let payload: Payload
    }

    private struct Builder {
        let sheet: Stylesheet
        let cache: MoonRenderCache
        var boxes: [RowLayout.PlacedBox] = []
        var images: [RowLayout.PlacedImage] = []
        var labels: [RowLayout.PlacedLabel] = []

        // MARK: Pass 1 - Single-Pass Measure

        func measure(_ node: Node, maxWidth: CGFloat, inherited: Inherited) -> Measured {
            if node.kind == .spacer {
                let minLen = node.number("min").map { CGFloat($0) } ?? 0
                return Measured(
                    size: CGSize(width: minLen, height: 0), boxSize: CGSize(width: minLen, height: 0),
                    margin: .zero, pad: .zero, fixedW: nil, fixedH: nil,
                    bg: nil, border: nil, borderWidth: 0, radius: 0, edges: nil, opacity: 1,
                    growsWide: false, shrinkable: false, payload: .spacer(min: minLen)
                )
            }

            let style = sheet.resolve(node)
            let next = mergeInherited(inherited, style: style)
            let margin = edges(style.margin)
            let pad = edges(style.padding)
            let opacity = Float(style.opacity ?? 1.0)
            let fixedW = node.number("width").map { CGFloat($0) }
            let fixedH = node.number("height").map { CGFloat($0) }
            let capW = node.number("max_width").map { CGFloat($0) }

            let availBoxW: CGFloat
            if let fixedW {
                availBoxW = fixedW
            } else {
                var w = maxWidth.isFinite ? max(0, maxWidth - margin.left - margin.right) : CGFloat.infinity
                if let capW { w = min(w, capW) }
                availBoxW = w
            }
            let innerMaxW = availBoxW.isFinite ? max(0, availBoxW - pad.left - pad.right) : CGFloat.infinity

            // Fast-path: small fixed-size rounded avatar or icon tile -> 1 shared CGImage bitmap.
            if node.kind == .column, let fw = fixedW, let fh = fixedH, fw <= 48, fh <= 48,
               let tile = tryRenderTile(node, style: style, size: CGSize(width: fw, height: fh), inherited: next) {
                let boxSize = CGSize(width: fw, height: fh)
                return Measured(
                    size: CGSize(width: fw + margin.left + margin.right, height: fh + margin.top + margin.bottom),
                    boxSize: boxSize, margin: margin, pad: .zero, fixedW: fw, fixedH: fh,
                    bg: nil, border: nil, borderWidth: 0, radius: 0, edges: nil, opacity: opacity,
                    growsWide: false, shrinkable: false, payload: .tile(bitmap: tile)
                )
            }

            let bg = cache.color(style.background, sheet: sheet)?.cgColor
            let hasBorder = style.edges != nil && style.edges != "none"
            let border = hasBorder ? cache.color(style.border ?? "border", sheet: sheet)?.cgColor : nil
            let borderW = CGFloat(style.borderWidth ?? 1)
            let radius = CGFloat(style.radius ?? 0)
            let grows = node.growsWide
            let canShrinkSelf = fixedW == nil && node.props["fixed"] == nil && node.props["shrink"] != .bool(false)

            switch node.kind {
            case .text:
                let text = node.string("text") ?? ""
                let lines = TextNode.lines(node) ?? 0
                let fk = cache.fontKey(for: next.font, digits: node.flag("digits"))
                let font = cache.font(for: fk)
                let content = cache.measureText(text, fontKey: fk, font: font, lines: lines, maxWidth: innerMaxW)
                let align: NSTextAlignment = switch node.string("align") {
                case "center": .center
                case "end": .right
                default: .left
                }
                let boxW = fixedW ?? min(availBoxW, content.width + pad.left + pad.right)
                let boxH = fixedH ?? (content.height + pad.top + pad.bottom)
                return Measured(
                    size: CGSize(width: boxW + margin.left + margin.right, height: boxH + margin.top + margin.bottom),
                    boxSize: CGSize(width: boxW, height: boxH), margin: margin, pad: pad,
                    fixedW: fixedW, fixedH: fixedH, bg: bg, border: border, borderWidth: borderW,
                    radius: radius, edges: style.edges, opacity: opacity,
                    growsWide: grows, shrinkable: canShrinkSelf,
                    payload: .text(text: text, font: font, color: next.color, lines: lines, align: align, id: node.string("id"))
                )

            case .badge:
                let text = node.string("text") ?? ""
                var badgeFont = next.font
                if badgeFont.size == nil && badgeFont.font == nil { badgeFont.font = "caption" }
                let fk = cache.fontKey(for: badgeFont, digits: node.flag("digits"))
                let font = cache.font(for: fk)
                let ts = cache.measureText(text, fontKey: fk, font: font, lines: 1, maxWidth: innerMaxW)
                let defaultPill = style.background == nil
                let content = defaultPill ? CGSize(width: ts.width + 12, height: ts.height + 2) : ts
                let boxW = fixedW ?? min(availBoxW, content.width + pad.left + pad.right)
                let boxH = fixedH ?? (content.height + pad.top + pad.bottom)
                return Measured(
                    size: CGSize(width: boxW + margin.left + margin.right, height: boxH + margin.top + margin.bottom),
                    boxSize: CGSize(width: boxW, height: boxH), margin: margin, pad: pad,
                    fixedW: fixedW, fixedH: fixedH, bg: bg, border: border, borderWidth: borderW,
                    radius: radius, edges: style.edges, opacity: opacity,
                    growsWide: grows, shrinkable: false,
                    payload: .badge(text: text, font: font, color: next.color, defaultPill: defaultPill, id: node.string("id"))
                )

            case .icon:
                let bmp = resolveIcon(node, inherited: next)
                let content = bmp?.size ?? CGSize(width: 14, height: 14)
                let boxW = fixedW ?? (content.width + pad.left + pad.right)
                let boxH = fixedH ?? (content.height + pad.top + pad.bottom)
                return Measured(
                    size: CGSize(width: boxW + margin.left + margin.right, height: boxH + margin.top + margin.bottom),
                    boxSize: CGSize(width: boxW, height: boxH), margin: margin, pad: pad,
                    fixedW: fixedW, fixedH: fixedH, bg: bg, border: border, borderWidth: borderW,
                    radius: radius, edges: style.edges, opacity: opacity,
                    growsWide: grows, shrinkable: false,
                    payload: .icon(bitmap: bmp)
                )

            case .divider:
                let px = 1.0 / cache.scale
                let contentW = innerMaxW.isFinite ? innerMaxW : px
                let boxW = fixedW ?? (contentW + pad.left + pad.right)
                let boxH = fixedH ?? (px + pad.top + pad.bottom)
                return Measured(
                    size: CGSize(width: boxW + margin.left + margin.right, height: boxH + margin.top + margin.bottom),
                    boxSize: CGSize(width: boxW, height: boxH), margin: margin, pad: pad,
                    fixedW: fixedW, fixedH: fixedH, bg: bg, border: border, borderWidth: borderW,
                    radius: radius, edges: style.edges, opacity: opacity,
                    growsWide: grows, shrinkable: false, payload: .divider
                )

            case .row:
                let gap = style.gap.map { CGFloat($0) } ?? node.spacing
                let box = BoxSpec(
                    fixedW: fixedW, fixedH: fixedH, margin: margin, pad: pad, bg: bg, border: border,
                    borderW: borderW, radius: radius, edges: style.edges, opacity: opacity, growsWide: grows
                )
                return measureRowChildren(
                    node.children, maxWidth: innerMaxW, box: box,
                    stack: StackSpec(gap: gap, align: node.string("align") ?? "center", justify: node.string("justify")),
                    inherited: next
                )

            case .column:
                let gap = style.gap.map { CGFloat($0) } ?? node.spacing
                let box = BoxSpec(
                    fixedW: fixedW, fixedH: fixedH, margin: margin, pad: pad, bg: bg, border: border,
                    borderW: borderW, radius: radius, edges: style.edges, opacity: opacity, growsWide: grows
                )
                return measureColumnChildren(
                    node.children, maxWidth: innerMaxW, box: box,
                    stack: StackSpec(gap: gap, align: node.string("align") ?? "start", justify: node.string("justify")),
                    inherited: next
                )

            default:
                return Measured(
                    size: .zero, boxSize: .zero, margin: margin, pad: pad,
                    fixedW: fixedW, fixedH: fixedH, bg: bg, border: border, borderWidth: borderW,
                    radius: radius, edges: style.edges, opacity: opacity,
                    growsWide: grows, shrinkable: false, payload: .divider
                )
            }
        }

        private func measureRowChildren(
            _ children: [Node], maxWidth: CGFloat, box: BoxSpec, stack: StackSpec, inherited: Inherited
        ) -> Measured {
            let count = children.count
            guard count > 0 else {
                let boxW = box.fixedW ?? (box.pad.left + box.pad.right)
                let boxH = box.fixedH ?? (box.pad.top + box.pad.bottom)
                return Measured(
                    size: CGSize(width: boxW + box.margin.left + box.margin.right, height: boxH + box.margin.top + box.margin.bottom),
                    boxSize: CGSize(width: boxW, height: boxH), margin: box.margin, pad: box.pad,
                    fixedW: box.fixedW, fixedH: box.fixedH, bg: box.bg, border: box.border, borderWidth: box.borderW,
                    radius: box.radius, edges: box.edges, opacity: box.opacity, growsWide: box.growsWide, shrinkable: false,
                    payload: .row(children: [], childWidths: [], gap: stack.gap, align: stack.align, justify: stack.justify)
                )
            }

            let totalGap = stack.gap * CGFloat(count - 1)
            var measuredChildren: [Measured] = []
            measuredChildren.reserveCapacity(count)
            var naturalWidths = [CGFloat](repeating: 0, count: count)
            var spacerCount = 0
            var anyShrinkable = false

            for i in 0..<count {
                let m = measure(children[i], maxWidth: .infinity, inherited: inherited)
                measuredChildren.append(m)
                naturalWidths[i] = m.size.width
                if case .spacer = m.payload { spacerCount += 1 }
                if m.shrinkable { anyShrinkable = true }
            }

            let avail = maxWidth.isFinite ? max(0, maxWidth - totalGap) : CGFloat.infinity
            let widths = distributeRowWidths(children: measuredChildren, naturalWidths: naturalWidths, available: avail)

            var maxH: CGFloat = 0
            var usedW: CGFloat = 0
            for i in 0..<count {
                usedW += widths[i]
                if case .spacer = measuredChildren[i].payload { continue }
                if widths[i] + 0.5 < naturalWidths[i] {
                    measuredChildren[i] = measure(children[i], maxWidth: widths[i], inherited: inherited)
                }
                maxH = max(maxH, measuredChildren[i].size.height)
            }

            let contentW = ((spacerCount > 0 || stack.justify != nil) && maxWidth.isFinite) ? maxWidth : min(maxWidth, usedW + totalGap)
            let boxW = box.fixedW ?? (contentW + box.pad.left + box.pad.right)
            let boxH = box.fixedH ?? (maxH + box.pad.top + box.pad.bottom)
            let canShrink = box.fixedW == nil && (box.growsWide || anyShrinkable)
            return Measured(
                size: CGSize(width: boxW + box.margin.left + box.margin.right, height: boxH + box.margin.top + box.margin.bottom),
                boxSize: CGSize(width: boxW, height: boxH), margin: box.margin, pad: box.pad,
                fixedW: box.fixedW, fixedH: box.fixedH, bg: box.bg, border: box.border, borderWidth: box.borderW,
                radius: box.radius, edges: box.edges, opacity: box.opacity, growsWide: box.growsWide, shrinkable: canShrink,
                payload: .row(children: measuredChildren, childWidths: widths, gap: stack.gap, align: stack.align, justify: stack.justify)
            )
        }

        func measureColumnChildren(
            _ children: [Node], maxWidth: CGFloat, box: BoxSpec, stack: StackSpec, inherited: Inherited
        ) -> Measured {
            let count = children.count
            guard count > 0 else {
                let boxW = box.fixedW ?? (box.pad.left + box.pad.right)
                let boxH = box.fixedH ?? (box.pad.top + box.pad.bottom)
                return Measured(
                    size: CGSize(width: boxW + box.margin.left + box.margin.right, height: boxH + box.margin.top + box.margin.bottom),
                    boxSize: CGSize(width: boxW, height: boxH), margin: box.margin, pad: box.pad,
                    fixedW: box.fixedW, fixedH: box.fixedH, bg: box.bg, border: box.border, borderWidth: box.borderW,
                    radius: box.radius, edges: box.edges, opacity: box.opacity, growsWide: box.growsWide, shrinkable: false,
                    payload: .column(children: [], gap: stack.gap, align: stack.align, justify: stack.justify)
                )
            }

            var measuredChildren: [Measured] = []
            measuredChildren.reserveCapacity(count)
            var totalH: CGFloat = 0
            var maxW: CGFloat = 0
            var anyShrinkable = false
            for i in 0..<count {
                if i > 0 { totalH += stack.gap }
                let m = measure(children[i], maxWidth: maxWidth, inherited: inherited)
                measuredChildren.append(m)
                if case .spacer(let minLen) = m.payload {
                    totalH += minLen
                } else {
                    totalH += m.size.height
                    maxW = max(maxW, m.size.width)
                }
                if m.shrinkable { anyShrinkable = true }
            }

            let contentW = maxWidth.isFinite ? min(maxWidth, maxW) : maxW
            let boxW = box.fixedW ?? (contentW + box.pad.left + box.pad.right)
            let boxH = box.fixedH ?? (totalH + box.pad.top + box.pad.bottom)
            let canShrink = box.fixedW == nil && (box.growsWide || anyShrinkable)
            return Measured(
                size: CGSize(width: boxW + box.margin.left + box.margin.right, height: boxH + box.margin.top + box.margin.bottom),
                boxSize: CGSize(width: boxW, height: boxH), margin: box.margin, pad: box.pad,
                fixedW: box.fixedW, fixedH: box.fixedH, bg: box.bg, border: box.border, borderWidth: box.borderW,
                radius: box.radius, edges: box.edges, opacity: box.opacity, growsWide: box.growsWide, shrinkable: canShrink,
                payload: .column(children: measuredChildren, gap: stack.gap, align: stack.align, justify: stack.justify)
            )
        }

        private func distributeRowWidths(children: [Measured], naturalWidths: [CGFloat], available: CGFloat) -> [CGFloat] {
            var widths = naturalWidths
            guard available.isFinite else { return widths }

            var spacerCount = 0
            var growCount = 0
            var sumW: CGFloat = 0
            for i in children.indices {
                sumW += widths[i]
                if case .spacer = children[i].payload {
                    spacerCount += 1
                } else if children[i].growsWide {
                    growCount += 1
                }
            }

            if sumW <= available {
                let surplus = available - sumW
                if spacerCount > 0 {
                    let each = surplus / CGFloat(spacerCount)
                    for i in children.indices {
                        if case .spacer = children[i].payload { widths[i] += each }
                    }
                } else if growCount > 0 {
                    let each = surplus / CGFloat(growCount)
                    for i in children.indices where children[i].growsWide {
                        widths[i] += each
                    }
                }
                return widths
            }

            var overflow = sumW - available
            var shrinkable: [Int] = []
            for i in children.indices where children[i].shrinkable { shrinkable.append(i) }
            if shrinkable.count > 1 {
                shrinkable.sort { widths[$0] > widths[$1] }
            }
            for i in shrinkable where overflow > 0 {
                let take = min(overflow, max(0, widths[i] - 12))
                widths[i] -= take
                overflow -= take
            }
            return widths
        }

        // MARK: Pass 2 - Single-Pass Place (Zero Style/Font/Icon Lookups)

        mutating func place(_ m: Measured, origin: CGPoint, offeredWidth: CGFloat, stretchWidth: Bool) {
            if case .spacer = m.payload { return }
            let boxOrigin = CGPoint(x: origin.x + m.margin.left, y: origin.y + m.margin.top)
            let maxBoxW = max(0, offeredWidth - m.margin.left - m.margin.right)
            let boxW = m.fixedW ?? (stretchWidth || m.growsWide ? maxBoxW : min(maxBoxW, m.boxSize.width))
            let boxH = m.fixedH ?? m.boxSize.height

            if m.bg != nil || m.border != nil {
                boxes.append(RowLayout.PlacedBox(
                    frame: CGRect(x: boxOrigin.x, y: boxOrigin.y, width: boxW, height: boxH),
                    background: m.bg, border: m.border, borderWidth: m.borderWidth,
                    radius: m.radius, edges: m.edges, opacity: m.opacity
                ))
            }

            let innerOrigin = CGPoint(x: boxOrigin.x + m.pad.left, y: boxOrigin.y + m.pad.top)
            let innerW = max(0, boxW - m.pad.left - m.pad.right)
            let innerH = max(0, boxH - m.pad.top - m.pad.bottom)

            switch m.payload {
            case .spacer:
                break

            case .tile(let bmp):
                images.append(RowLayout.PlacedImage(
                    frame: CGRect(x: boxOrigin.x, y: boxOrigin.y, width: boxW, height: boxH),
                    image: bmp.image, scale: bmp.scale, opacity: m.opacity
                ))

            case .icon(let bmp):
                if let bmp {
                    images.append(RowLayout.PlacedImage(
                        frame: CGRect(origin: innerOrigin, size: bmp.size),
                        image: bmp.image, scale: bmp.scale, opacity: m.opacity
                    ))
                }

            case .text(let text, let font, let color, let lines, let align, let id):
                labels.append(RowLayout.PlacedLabel(
                    frame: CGRect(x: innerOrigin.x, y: innerOrigin.y, width: innerW, height: innerH),
                    text: text, font: font, color: color, lines: lines,
                    alignment: align, lineBreakMode: .byTruncatingTail, opacity: m.opacity, identifier: id
                ))

            case .badge(let text, let font, let color, let defaultPill, let id):
                if defaultPill {
                    let pillFrame = CGRect(x: innerOrigin.x, y: innerOrigin.y, width: innerW, height: innerH)
                    let tintFill = UIColor.tintColor.resolvedColor(with: cache.traits).withAlphaComponent(0.15)
                    boxes.append(RowLayout.PlacedBox(
                        frame: pillFrame, background: tintFill.cgColor, border: nil,
                        borderWidth: 0, radius: innerH / 2, edges: nil, opacity: m.opacity
                    ))
                    labels.append(RowLayout.PlacedLabel(
                        frame: CGRect(x: innerOrigin.x + 6, y: innerOrigin.y + 1, width: max(0, innerW - 12), height: max(0, innerH - 2)),
                        text: text, font: font, color: color, lines: 1,
                        alignment: .center, lineBreakMode: .byTruncatingTail, opacity: m.opacity, identifier: id
                    ))
                } else {
                    labels.append(RowLayout.PlacedLabel(
                        frame: CGRect(x: innerOrigin.x, y: innerOrigin.y, width: innerW, height: innerH),
                        text: text, font: font, color: color, lines: 1,
                        alignment: .left, lineBreakMode: .byTruncatingTail, opacity: m.opacity, identifier: id
                    ))
                }

            case .divider:
                let px = 1.0 / cache.scale
                let sep = UIColor.separator.resolvedColor(with: cache.traits)
                boxes.append(RowLayout.PlacedBox(
                    frame: CGRect(x: innerOrigin.x, y: innerOrigin.y, width: innerW, height: px),
                    background: sep.cgColor, border: nil, borderWidth: 0, radius: 0, edges: nil, opacity: m.opacity
                ))

            case .row(let children, let childWidths, let gap, let align, let justify):
                guard !children.isEmpty else { return }
                let totalGap = gap * CGFloat(children.count - 1)
                var spacerCount = 0
                var sumW: CGFloat = 0
                for i in children.indices {
                    sumW += childWidths[i]
                    if case .spacer = children[i].payload { spacerCount += 1 }
                }
                let totalAllocated = sumW + totalGap
                let extra = max(0, innerW - totalAllocated)
                var x = innerOrigin.x
                var spacerBoost: CGFloat = 0
                if spacerCount > 0 && extra > 0.5 {
                    spacerBoost = extra / CGFloat(spacerCount)
                } else if spacerCount == 0, let justify {
                    if justify == "center" { x += extra / 2 } else if justify == "end" { x += extra }
                }
                let betweenExtra: CGFloat = (spacerCount == 0 && justify == "between" && children.count > 1)
                    ? extra / CGFloat(children.count - 1) : 0

                for i in children.indices {
                    let child = children[i]
                    var w = childWidths[i]
                    if case .spacer = child.payload {
                        w += spacerBoost
                    } else {
                        let h = child.size.height
                        let y: CGFloat = switch align {
                        case "start": innerOrigin.y
                        case "end": innerOrigin.y + innerH - h
                        default: innerOrigin.y + (innerH - h) / 2
                        }
                        place(child, origin: CGPoint(x: x, y: y), offeredWidth: w, stretchWidth: child.growsWide)
                    }
                    x += w + gap + betweenExtra
                }

            case .column(let children, let gap, let align, let justify):
                guard !children.isEmpty else { return }
                let totalGap = gap * CGFloat(children.count - 1)
                var spacerCount = 0
                var fixedSumH: CGFloat = 0
                for child in children {
                    if case .spacer(let minLen) = child.payload {
                        spacerCount += 1
                        fixedSumH += minLen
                    } else {
                        fixedSumH += child.size.height
                    }
                }
                let extraH = max(0, innerH - fixedSumH - totalGap)
                let spacerShare = spacerCount > 0 ? extraH / CGFloat(spacerCount) : 0
                var y = innerOrigin.y
                if spacerCount == 0, let justify {
                    if justify == "center" { y += extraH / 2 } else if justify == "end" { y += extraH }
                }

                for child in children {
                    if case .spacer(let minLen) = child.payload {
                        y += minLen + spacerShare + gap
                        continue
                    }
                    let childW = child.size.width
                    let childX: CGFloat = switch align {
                    case "center": innerOrigin.x + max(0, (innerW - childW) / 2)
                    case "end": innerOrigin.x + max(0, innerW - childW)
                    default: innerOrigin.x
                    }
                    let isStack: Bool
                    switch child.payload {
                    case .row, .column: isStack = true
                    default: isStack = false
                    }
                    let stretch = (align == "start" || align == "stretch") && (child.growsWide || isStack)
                    let offerW = (align == "center" || align == "end") ? min(innerW, childW) : innerW
                    place(child, origin: CGPoint(x: childX, y: y), offeredWidth: offerW, stretchWidth: stretch)
                    y += child.size.height + gap
                }
            }
        }

        // MARK: Helpers

        private func tryRenderTile(_ node: Node, style: StyleRule, size: CGSize, inherited: Inherited) -> MoonRenderCache.CachedBitmap? {
            guard let bg = cache.color(style.background, sheet: sheet) else { return nil }
            let radius = CGFloat(style.radius ?? 0)
            var singleChild: Node?
            for child in node.children where child.kind != .spacer {
                if singleChild != nil { return nil }
                singleChild = child
            }
            guard let inner = singleChild else { return nil }
            let innerStyle = sheet.resolve(inner)
            let innerNext = mergeInherited(inherited, style: innerStyle)
            let hasBorder = style.edges != nil && style.edges != "none"
            let border = hasBorder ? cache.color(style.border ?? "border", sheet: sheet) : nil
            let borderW = CGFloat(style.borderWidth ?? 1)

            if inner.kind == .text, let text = inner.string("text"), text.count <= 4 {
                let fk = cache.fontKey(for: innerNext.font, digits: inner.flag("digits"))
                let font = cache.font(for: fk)
                return cache.tileBitmap(MoonRenderCache.TileRequest(
                    size: size, radius: radius, background: bg, border: border, borderWidth: borderW,
                    text: MoonRenderCache.TileText(string: text, fontKey: fk, font: font, color: innerNext.color),
                    symbol: nil
                ))
            } else if inner.kind == .icon, let name = inner.string("name").flatMap(Icons.symbol) {
                let fk = cache.fontKey(for: innerNext.font, digits: false)
                let font = cache.font(for: fk)
                let color = cache.color(inner.string("tint"), sheet: sheet) ?? innerNext.color
                let weight = MoonRenderCache.symbolWeight(innerNext.font.weight)
                return cache.tileBitmap(MoonRenderCache.TileRequest(
                    size: size, radius: radius, background: bg, border: border, borderWidth: borderW,
                    text: nil,
                    symbol: MoonRenderCache.SymbolRequest(
                        symbol: name, pointSize: font.pointSize, weight: weight,
                        color: color, fill: inner.flag("fill"), rendering: inner.string("rendering")
                    )
                ))
            }
            return nil
        }

        private func resolveIcon(_ node: Node, inherited: Inherited) -> MoonRenderCache.CachedBitmap? {
            guard let name = node.string("name").flatMap(Icons.symbol) else { return nil }
            let fk = cache.fontKey(for: inherited.font, digits: false)
            let font = cache.font(for: fk)
            let color = cache.color(node.string("tint"), sheet: sheet) ?? inherited.color
            let weight = MoonRenderCache.symbolWeight(inherited.font.weight)
            return cache.symbolBitmap(MoonRenderCache.SymbolRequest(
                symbol: name, pointSize: font.pointSize, weight: weight,
                color: color, fill: node.flag("fill"), rendering: node.string("rendering")
            ))
        }

        private func mergeInherited(_ parent: Inherited, style: StyleRule) -> Inherited {
            var next = parent
            if let color = cache.color(style.color, sheet: sheet) { next.color = color }
            if style.size != nil || style.font != nil {
                next.font.size = style.size
                next.font.font = style.font
            }
            if let weight = style.weight { next.font.weight = weight }
            if let design = style.design { next.font.design = design }
            return next
        }

        private func edges(_ e: Edges?) -> UIEdgeInsets {
            guard let e else { return .zero }
            return UIEdgeInsets(top: CGFloat(e.top), left: CGFloat(e.leading), bottom: CGFloat(e.bottom), right: CGFloat(e.trailing))
        }
    }
}
#endif
