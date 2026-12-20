#if os(iOS)
import CoreText
import MoonKit
import UIKit

/// Trait-keyed cache of resolved UIKit fonts, colors, shared paragraph styles,
/// pre-rendered SF Symbol & avatar/tile CGImage bitmaps, text measurements,
/// and exact row heights & layouts. Automatically invalidated on Dynamic Type,
/// Light/Dark appearance, or display scale changes.
@MainActor
final class MoonRenderCache {
    struct TraitKey: Hashable {
        let style: UIUserInterfaceStyle
        let scale: Int
        let category: UIContentSizeCategory

        init(_ traits: UITraitCollection) {
            style = traits.userInterfaceStyle
            let s = traits.displayScale > 0 ? traits.displayScale : 3.0
            scale = Int((s * 10).rounded())
            category = traits.preferredContentSizeCategory
        }
    }

    struct FontKey: Hashable {
        let size: Double?
        let weight: String?
        let font: String?
        let design: String?
        let digits: Bool
    }

    struct ColorKey: Hashable {
        let resolved: String
        let name: String
        let percent: String?
        let dark: Bool
    }

    struct SymbolKey: Hashable {
        let symbol: String
        let pointSize: Int // tenths of a point
        let weightRaw: Int
        let colorRGBA: UInt32
        let fill: Bool
        let rendering: String?
    }

    struct TileKey: Hashable {
        let width: Int // tenths
        let height: Int // tenths
        let radius: Int // tenths
        let bgRGBA: UInt32
        let borderRGBA: UInt32
        let borderWidth: Int // tenths
        let text: String?
        let fontKey: FontKey?
        let textRGBA: UInt32
        let symbol: SymbolKey?
    }

    struct TextMeasureKey: Hashable {
        let text: String
        let fontKey: FontKey
        let lines: Int
        let maxWidth: Int // half-points
    }

    struct LayoutKey: Hashable {
        let digest: Int
        let widthKey: Int // half-points
        let hasAccessory: Bool
    }

    struct CachedBitmap {
        let image: CGImage
        let size: CGSize
        let scale: CGFloat
    }

    private(set) var traits: UITraitCollection
    private(set) var traitKey: TraitKey
    private(set) var scale: CGFloat
    private(set) var isDark: Bool

    struct LineLimitKey: Hashable {
        let fontKey: FontKey
        let lines: Int
    }

    private var stylesheetHash: Int = 0
    private var fonts: [FontKey: UIFont] = [:]
    private var lineLimitHeights: [LineLimitKey: CGFloat] = [:]
    private var colors: [ColorKey: UIColor?] = [:]
    private var symbols: [SymbolKey: CachedBitmap] = [:]
    private var tiles: [TileKey: CachedBitmap] = [:]
    private var textSizes: [TextMeasureKey: CGSize] = [:]
    private var nativeEligibility: [Int: Bool] = [:]
    private var heights: [LayoutKey: CGFloat] = [:]
    private var layouts: [LayoutKey: RowLayout] = [:]
    private var layoutOrder: [LayoutKey] = []

    /// Shared immutable paragraph styles and image renderer format so
    /// measurement and bitmap rendering never allocate per call.
    let singleLineParagraph: NSParagraphStyle
    let multiLineParagraph: NSParagraphStyle
    private var rendererFormat: UIGraphicsImageRendererFormat

    init(traits: UITraitCollection) {
        self.traits = traits
        self.traitKey = TraitKey(traits)
        let resolvedScale = traits.displayScale > 0 ? traits.displayScale : 3.0
        self.scale = resolvedScale
        self.isDark = traits.userInterfaceStyle == .dark

        let single = NSMutableParagraphStyle()
        single.lineBreakMode = .byTruncatingTail
        singleLineParagraph = single.copy() as? NSParagraphStyle ?? NSParagraphStyle()

        let multi = NSMutableParagraphStyle()
        multi.lineBreakMode = .byWordWrapping
        multiLineParagraph = multi.copy() as? NSParagraphStyle ?? NSParagraphStyle()

        let fmt = UIGraphicsImageRendererFormat()
        fmt.scale = resolvedScale
        fmt.opaque = false
        rendererFormat = fmt

        fonts.reserveCapacity(32)
        colors.reserveCapacity(64)
        symbols.reserveCapacity(32)
        tiles.reserveCapacity(32)
        textSizes.reserveCapacity(256)
        nativeEligibility.reserveCapacity(256)
        heights.reserveCapacity(256)
        layouts.reserveCapacity(256)
        layoutOrder.reserveCapacity(256)
    }

    /// Invalidates caches when Dynamic Type, Light/Dark, or scale changes.
    /// Returns `true` if any cached state was invalidated.
    @discardableResult
    func sync(traits newTraits: UITraitCollection, sheet: Stylesheet) -> Bool {
        let nextKey = TraitKey(newTraits)
        var hasher = Hasher()
        hasher.combine(sheet.color("ground", dark: nextKey.style == .dark))
        hasher.combine(sheet.color("accent", dark: nextKey.style == .dark))
        let nextSheetHash = hasher.finalize()

        if nextKey != traitKey {
            traits = newTraits
            traitKey = nextKey
            let resolvedScale = newTraits.displayScale > 0 ? newTraits.displayScale : 3.0
            scale = resolvedScale
            isDark = newTraits.userInterfaceStyle == .dark
            let fmt = UIGraphicsImageRendererFormat()
            fmt.scale = resolvedScale
            fmt.opaque = false
            rendererFormat = fmt
            stylesheetHash = nextSheetHash
            clearAll()
            return true
        } else if nextSheetHash != stylesheetHash {
            stylesheetHash = nextSheetHash
            colors.removeAll(keepingCapacity: true)
            symbols.removeAll(keepingCapacity: true)
            tiles.removeAll(keepingCapacity: true)
            nativeEligibility.removeAll(keepingCapacity: true)
            heights.removeAll(keepingCapacity: true)
            layouts.removeAll(keepingCapacity: true)
            layoutOrder.removeAll(keepingCapacity: true)
            return true
        }
        return false
    }

    func invalidateSheet() {
        colors.removeAll(keepingCapacity: true)
        symbols.removeAll(keepingCapacity: true)
        tiles.removeAll(keepingCapacity: true)
        nativeEligibility.removeAll(keepingCapacity: true)
        heights.removeAll(keepingCapacity: true)
        layouts.removeAll(keepingCapacity: true)
        layoutOrder.removeAll(keepingCapacity: true)
    }

    private func clearAll() {
        fonts.removeAll(keepingCapacity: true)
        lineLimitHeights.removeAll(keepingCapacity: true)
        colors.removeAll(keepingCapacity: true)
        symbols.removeAll(keepingCapacity: true)
        tiles.removeAll(keepingCapacity: true)
        textSizes.removeAll(keepingCapacity: true)
        nativeEligibility.removeAll(keepingCapacity: true)
        heights.removeAll(keepingCapacity: true)
        layouts.removeAll(keepingCapacity: true)
        layoutOrder.removeAll(keepingCapacity: true)
    }

    // MARK: - Eligibility & Layout Caches

    func cachedEligibility(for digest: Int) -> Bool? {
        nativeEligibility[digest]
    }

    func setEligibility(_ eligible: Bool, for digest: Int) {
        if nativeEligibility.count >= 4096 { nativeEligibility.removeAll(keepingCapacity: true) }
        nativeEligibility[digest] = eligible
    }

    func cachedHeight(for key: LayoutKey) -> CGFloat? {
        heights[key]
    }

    func cachedLayout(for key: LayoutKey) -> RowLayout? {
        layouts[key]
    }

    func store(layout: RowLayout, for key: LayoutKey) {
        if heights.count >= 2048 { heights.removeAll(keepingCapacity: true) }
        heights[key] = layout.size.height

        if layouts[key] == nil {
            if layoutOrder.count >= 128 {
                let oldest = layoutOrder.removeFirst()
                layouts.removeValue(forKey: oldest)
            }
            layoutOrder.append(key)
        }
        layouts[key] = layout
    }

    // MARK: - Fonts

    func fontKey(for style: StyleRule, digits: Bool = false) -> FontKey {
        FontKey(size: style.size, weight: style.weight, font: style.font, design: style.design, digits: digits)
    }

    func font(for key: FontKey) -> UIFont {
        if let cached = fonts[key] { return cached }
        let made = makeFont(key)
        if fonts.count >= 512 { fonts.removeAll(keepingCapacity: true) }
        fonts[key] = made
        return made
    }

    private func makeFont(_ key: FontKey) -> UIFont {
        let weight = Self.uiWeight(key.weight)
        let design = Self.uiDesign(key.design)

        var base: UIFont
        if let size = key.size {
            base = UIFont.systemFont(ofSize: CGFloat(size), weight: weight ?? .regular)
        } else if let textStyle = Self.uiTextStyle(key.font) {
            base = UIFont.preferredFont(forTextStyle: textStyle, compatibleWith: traits)
            if let weight {
                let desc = base.fontDescriptor.addingAttributes([.traits: [UIFontDescriptor.TraitKey.weight: weight]])
                base = UIFont(descriptor: desc, size: base.pointSize)
            }
        } else if weight != nil || design != nil {
            base = UIFont.preferredFont(forTextStyle: .body, compatibleWith: traits)
            if let weight {
                let desc = base.fontDescriptor.addingAttributes([.traits: [UIFontDescriptor.TraitKey.weight: weight]])
                base = UIFont(descriptor: desc, size: base.pointSize)
            }
        } else {
            base = UIFont.preferredFont(forTextStyle: .body, compatibleWith: traits)
        }

        if let design, let designed = base.fontDescriptor.withDesign(design) {
            base = UIFont(descriptor: designed, size: base.pointSize)
        }

        if key.digits {
            let feature: [UIFontDescriptor.FeatureKey: Int] = [
                .type: kNumberSpacingType,
                .selector: kMonospacedNumbersSelector,
            ]
            let desc = base.fontDescriptor.addingAttributes([.featureSettings: [feature]])
            base = UIFont(descriptor: desc, size: base.pointSize)
        }
        return base
    }

    static func uiTextStyle(_ name: String?) -> UIFont.TextStyle? {
        switch name {
        case "largeTitle": .largeTitle
        case "title": .title1
        case "title2": .title2
        case "title3": .title3
        case "headline": .headline
        case "subheadline": .subheadline
        case "body": .body
        case "callout": .callout
        case "footnote": .footnote
        case "caption": .caption1
        case "caption2": .caption2
        default: nil
        }
    }

    static func uiWeight(_ name: String?) -> UIFont.Weight? {
        switch name {
        case "ultralight": .ultraLight
        case "thin": .thin
        case "light": .light
        case "regular": .regular
        case "medium": .medium
        case "semibold": .semibold
        case "bold": .bold
        case "heavy": .heavy
        case "black": .black
        default: nil
        }
    }

    static func uiDesign(_ name: String?) -> UIFontDescriptor.SystemDesign? {
        switch name {
        case "monospaced", "mono": .monospaced
        case "rounded": .rounded
        case "serif": .serif
        default: nil
        }
    }

    static func symbolWeight(_ name: String?) -> UIImage.SymbolWeight {
        switch name {
        case "ultralight": .ultraLight
        case "thin": .thin
        case "light": .light
        case "regular": .regular
        case "medium": .medium
        case "semibold": .semibold
        case "bold": .bold
        case "heavy": .heavy
        case "black": .black
        default: .regular
        }
    }

    // MARK: - Colors

    func color(_ value: String?, sheet: Stylesheet) -> UIColor? {
        guard let value else { return nil }
        let name: String
        let percent: String?
        if let slash = value.firstIndex(of: "/") {
            name = String(value[..<slash])
            percent = String(value[value.index(after: slash)...])
        } else {
            name = value
            percent = nil
        }
        let resolved = sheet.color(name, dark: isDark)
        let key = ColorKey(resolved: resolved, name: name, percent: percent, dark: isDark)
        if let cached = colors[key] { return cached }
        var made = Self.parseHex(resolved) ?? Self.systemColor(name, traits: traits)
        if let percent, let pct = Double(percent) {
            made = made?.withAlphaComponent(CGFloat(pct / 100))
        }
        if colors.count >= 2048 { colors.removeAll(keepingCapacity: true) }
        colors[key] = made
        return made
    }

    func rgba(_ color: UIColor) -> UInt32 {
        let resolved = color.resolvedColor(with: traits)
        var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
        resolved.getRed(&r, green: &g, blue: &b, alpha: &a)
        let ri = UInt32(max(0, min(255, Int((r * 255).rounded()))))
        let gi = UInt32(max(0, min(255, Int((g * 255).rounded()))))
        let bi = UInt32(max(0, min(255, Int((b * 255).rounded()))))
        let ai = UInt32(max(0, min(255, Int((a * 255).rounded()))))
        return (ri << 24) | (gi << 16) | (bi << 8) | ai
    }

    private static func parseHex(_ hex: String) -> UIColor? {
        guard hex.hasPrefix("#") else { return nil }
        var digits = String(hex.dropFirst())
        if digits.count == 3 { digits = digits.map { "\($0)\($0)" }.joined() }
        if digits.count == 6 { digits += "ff" }
        guard digits.count == 8, let value = UInt32(digits, radix: 16) else { return nil }
        return UIColor(
            red: CGFloat(value >> 24 & 0xFF) / 255,
            green: CGFloat(value >> 16 & 0xFF) / 255,
            blue: CGFloat(value >> 8 & 0xFF) / 255,
            alpha: CGFloat(value & 0xFF) / 255
        )
    }

    private static func systemColor(_ name: String, traits: UITraitCollection) -> UIColor? {
        let dynamic: UIColor? = switch name {
        case "primary", "foreground": .label
        case "secondary", "muted-foreground": .secondaryLabel
        case "tertiary": .tertiaryLabel
        case "tint", "accent": .tintColor
        case "accent-foreground": .white
        case "red", "danger": .systemRed
        case "orange", "warning": .systemOrange
        case "success", "green": .systemGreen
        case "yellow": .systemYellow
        case "mint": .systemMint
        case "teal": .systemTeal
        case "cyan": .systemCyan
        case "blue": .systemBlue
        case "indigo": .systemIndigo
        case "purple": .systemPurple
        case "pink": .systemPink
        case "brown": .systemBrown
        case "gray": .systemGray
        case "white": .white
        case "black": .black
        case "clear": .clear
        case "list-hover": UIColor.tintColor.withAlphaComponent(0.08)
        case "list-active": UIColor.tintColor.withAlphaComponent(0.15)
        case "background": .systemBackground
        case "grouped", "sidebar": .systemGroupedBackground
        case "fill", "muted": .secondarySystemFill
        case "separator", "border": .separator
        case "secondaryGrouped", "card": .secondarySystemGroupedBackground
        default: nil
        }
        return dynamic?.resolvedColor(with: traits)
    }

    // MARK: - Text Measurement

    private func lineLimitHeight(fontKey: FontKey, font: UIFont, lines: Int) -> CGFloat {
        let key = LineLimitKey(fontKey: fontKey, lines: lines)
        if let cached = lineLimitHeights[key] { return cached }
        let sample = Array(repeating: "Ag", count: lines).joined(separator: "\n")
        let rect = (sample as NSString).boundingRect(
            with: CGSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude),
            options: [.usesLineFragmentOrigin, .usesFontLeading],
            attributes: [.font: font, .paragraphStyle: multiLineParagraph],
            context: nil
        )
        let h = max(ceil(font.lineHeight * CGFloat(lines)), ceil(rect.height))
        if lineLimitHeights.count >= 256 { lineLimitHeights.removeAll(keepingCapacity: true) }
        lineLimitHeights[key] = h
        return h
    }

    func measureText(_ text: String, fontKey: FontKey, font: UIFont, lines: Int, maxWidth: CGFloat) -> CGSize {
        if text.isEmpty { return CGSize(width: 0, height: ceil(font.lineHeight)) }
        let widthKey = maxWidth.isFinite ? Int((maxWidth * 2).rounded()) : Int.max
        let key = TextMeasureKey(text: text, fontKey: fontKey, lines: lines, maxWidth: widthKey)
        if let cached = textSizes[key] { return cached }

        let measured: CGSize
        let hasNewline = text.utf8.contains(0x0A)
        if lines == 1 || !hasNewline {
            let natural = (text as NSString).size(withAttributes: [.font: font])
            let natW = ceil(natural.width)
            if lines == 1 || !maxWidth.isFinite || natW <= maxWidth {
                let w = maxWidth.isFinite ? min(natW, maxWidth) : natW
                measured = CGSize(width: w, height: ceil(natural.height))
            } else {
                let limitWidth = max(1, maxWidth)
                let capHeight = lines > 0 ? lineLimitHeight(fontKey: fontKey, font: font, lines: lines) : CGFloat.greatestFiniteMagnitude
                let rect = (text as NSString).boundingRect(
                    with: CGSize(width: limitWidth, height: CGFloat.greatestFiniteMagnitude),
                    options: [.usesLineFragmentOrigin, .usesFontLeading, .truncatesLastVisibleLine],
                    attributes: [.font: font, .paragraphStyle: multiLineParagraph],
                    context: nil
                )
                let cappedHeight = lines > 0 ? min(ceil(rect.height), capHeight) : ceil(rect.height)
                measured = CGSize(width: min(ceil(rect.width), limitWidth), height: max(ceil(font.lineHeight), cappedHeight))
            }
        } else {
            let limitWidth = maxWidth.isFinite ? max(1, maxWidth) : CGFloat.greatestFiniteMagnitude
            let capHeight = lines > 0 ? lineLimitHeight(fontKey: fontKey, font: font, lines: lines) : CGFloat.greatestFiniteMagnitude
            let rect = (text as NSString).boundingRect(
                with: CGSize(width: limitWidth, height: CGFloat.greatestFiniteMagnitude),
                options: [.usesLineFragmentOrigin, .usesFontLeading, .truncatesLastVisibleLine],
                attributes: [.font: font, .paragraphStyle: multiLineParagraph],
                context: nil
            )
            let cappedHeight = lines > 0 ? min(ceil(rect.height), capHeight) : ceil(rect.height)
            measured = CGSize(width: min(ceil(rect.width), limitWidth), height: max(ceil(font.lineHeight), cappedHeight))
        }

        if textSizes.count >= 2048 { textSizes.removeAll(keepingCapacity: true) }
        textSizes[key] = measured
        return measured
    }

    // MARK: - Pre-rendered SF Symbol & Avatar/Tile Bitmaps

    struct SymbolRequest {
        let symbol: String
        let pointSize: CGFloat
        let weight: UIImage.SymbolWeight
        let color: UIColor
        let fill: Bool
        let rendering: String?
    }

    struct TileText {
        let string: String
        let fontKey: FontKey
        let font: UIFont
        let color: UIColor
    }

    struct TileRequest {
        let size: CGSize
        let radius: CGFloat
        let background: UIColor
        let border: UIColor?
        let borderWidth: CGFloat
        let text: TileText?
        let symbol: SymbolRequest?
    }

    func symbolBitmap(_ req: SymbolRequest) -> CachedBitmap? {
        let key = SymbolKey(
            symbol: req.symbol, pointSize: Int((req.pointSize * 10).rounded()),
            weightRaw: req.weight.rawValue, colorRGBA: rgba(req.color), fill: req.fill, rendering: req.rendering
        )
        if let cached = symbols[key] { return cached }
        guard let rendered = renderSymbol(req) else { return nil }
        if symbols.count >= 512 { symbols.removeAll(keepingCapacity: true) }
        symbols[key] = rendered
        return rendered
    }

    private func renderSymbol(_ req: SymbolRequest) -> CachedBitmap? {
        let name = req.fill && !req.symbol.hasSuffix(".fill") ? "\(req.symbol).fill" : req.symbol
        var config = UIImage.SymbolConfiguration(pointSize: req.pointSize, weight: req.weight)
        switch req.rendering {
        case "hierarchical": config = config.applying(UIImage.SymbolConfiguration(hierarchicalColor: req.color))
        case "multicolor": config = config.applying(UIImage.SymbolConfiguration.preferringMulticolor())
        default: break
        }
        guard let raw = UIImage(systemName: name, withConfiguration: config)
            ?? UIImage(systemName: req.symbol, withConfiguration: config) else { return nil }
        let tinted: UIImage = (req.rendering == "multicolor" || req.rendering == "hierarchical")
            ? raw
            : raw.withTintColor(req.color, renderingMode: .alwaysOriginal)
        let size = tinted.size
        guard size.width > 0 && size.height > 0 else { return nil }
        let renderer = UIGraphicsImageRenderer(size: size, format: rendererFormat)
        let image = renderer.image { _ in
            tinted.draw(in: CGRect(origin: .zero, size: size))
        }
        guard let cgImage = image.cgImage else { return nil }
        return CachedBitmap(image: cgImage, size: size, scale: scale)
    }

    /// Pre-renders a small fixed-size rounded box containing either a centered
    /// single-character/short label (avatar) or a centered SF Symbol (icon tile)
    /// into one shared CGImage bitmap so cells reuse it via a bare CALayer.
    func tileBitmap(_ req: TileRequest) -> CachedBitmap? {
        let symKey: SymbolKey? = req.symbol.map {
            SymbolKey(
                symbol: $0.symbol, pointSize: Int(($0.pointSize * 10).rounded()),
                weightRaw: $0.weight.rawValue, colorRGBA: rgba($0.color), fill: $0.fill, rendering: $0.rendering
            )
        }
        let key = TileKey(
            width: Int((req.size.width * 10).rounded()), height: Int((req.size.height * 10).rounded()),
            radius: Int((req.radius * 10).rounded()), bgRGBA: rgba(req.background),
            borderRGBA: req.border.map { rgba($0) } ?? 0, borderWidth: Int((req.borderWidth * 10).rounded()),
            text: req.text?.string, fontKey: req.text?.fontKey, textRGBA: req.text.map { rgba($0.color) } ?? 0,
            symbol: symKey
        )
        if let cached = tiles[key] { return cached }

        let renderer = UIGraphicsImageRenderer(size: req.size, format: rendererFormat)
        let image = renderer.image { ctx in
            let rect = CGRect(origin: .zero, size: req.size)
            let path = UIBezierPath(roundedRect: rect, cornerRadius: req.radius)
            req.background.setFill()
            path.fill()
            if let border = req.border, req.borderWidth > 0 {
                let inset = req.borderWidth / 2
                let borderPath = UIBezierPath(
                    roundedRect: rect.insetBy(dx: inset, dy: inset), cornerRadius: max(0, req.radius - inset)
                )
                borderPath.lineWidth = req.borderWidth
                border.setStroke()
                borderPath.stroke()
            }
            if let text = req.text {
                let attrs: [NSAttributedString.Key: Any] = [.font: text.font, .foregroundColor: text.color]
                let textSize = (text.string as NSString).size(withAttributes: attrs)
                let origin = CGPoint(x: (req.size.width - textSize.width) / 2, y: (req.size.height - textSize.height) / 2)
                (text.string as NSString).draw(at: origin, withAttributes: attrs)
            } else if let symbol = req.symbol, let bmp = symbolBitmap(symbol) {
                let origin = CGPoint(x: (req.size.width - bmp.size.width) / 2, y: (req.size.height - bmp.size.height) / 2)
                ctx.cgContext.saveGState()
                ctx.cgContext.translateBy(x: origin.x, y: origin.y + bmp.size.height)
                ctx.cgContext.scaleBy(x: 1, y: -1)
                ctx.cgContext.draw(bmp.image, in: CGRect(origin: .zero, size: bmp.size))
                ctx.cgContext.restoreGState()
            }
        }
        guard let cgImage = image.cgImage else { return nil }
        let cached = CachedBitmap(image: cgImage, size: req.size, scale: scale)
        if tiles.count >= 256 { tiles.removeAll(keepingCapacity: true) }
        tiles[key] = cached
        return cached
    }
}
#endif
