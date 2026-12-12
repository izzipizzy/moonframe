#if os(iOS)
import MoonKit
import SwiftUI
import UIKit

/// Recycled `UILabel` + bare `CALayer` pool for rendering a `RowLayout` with
/// zero full-row CoreGraphics backing stores.
@MainActor
final class MoonLayerPool {
    private unowned let container: UIView
    private var boxLayers: [CALayer] = []
    private var imageLayers: [CALayer] = []
    private var imageRefs: [CGImage?] = []
    private var imageFrames: [CGRect] = []
    private var imageOpacities: [Float] = []
    private var labels: [UILabel] = []
    private var labelAlphas: [Float] = []
    private var labelIDs: [String?] = []
    private var activeBoxes = 0
    private var activeImages = 0
    private var activeLabels = 0

    init(container: UIView) {
        self.container = container
    }

    func apply(_ layout: RowLayout, offset: CGPoint) {
        // 1. Bare background / border / divider CALayers (zero backing store).
        let boxCount = layout.boxes.count
        if boxCount > 0 || activeBoxes > 0 {
            while boxLayers.count < boxCount {
                let layer = CALayer()
                layer.actions = Self.disabledActions
                container.layer.insertSublayer(layer, at: UInt32(boxLayers.count))
                boxLayers.append(layer)
            }
            for i in 0..<boxCount {
                let item = layout.boxes[i]
                let layer = boxLayers[i]
                if layer.isHidden { layer.isHidden = false }
                if layer.opacity != item.opacity { layer.opacity = item.opacity }
                var frame = item.frame.offsetBy(dx: offset.x, dy: offset.y)
                if let edges = item.edges, edges != "all", let border = item.border {
                    switch edges {
                    case "top": frame.size.height = item.borderWidth
                    case "bottom":
                        frame.origin.y = frame.maxY - item.borderWidth
                        frame.size.height = item.borderWidth
                    case "left": frame.size.width = item.borderWidth
                    case "right":
                        frame.origin.x = frame.maxX - item.borderWidth
                        frame.size.width = item.borderWidth
                    default: break
                    }
                    if layer.frame != frame { layer.frame = frame }
                    layer.backgroundColor = border
                    if layer.borderWidth != 0 { layer.borderWidth = 0 }
                    if layer.borderColor != nil { layer.borderColor = nil }
                    if layer.cornerRadius != 0 { layer.cornerRadius = 0 }
                } else {
                    if layer.frame != frame { layer.frame = frame }
                    layer.backgroundColor = item.background
                    if layer.cornerRadius != item.radius {
                        layer.cornerRadius = item.radius
                        if item.radius > 0 { layer.cornerCurve = .continuous }
                    }
                    if let border = item.border, item.borderWidth > 0 {
                        layer.borderColor = border
                        if layer.borderWidth != item.borderWidth { layer.borderWidth = item.borderWidth }
                    } else if layer.borderWidth != 0 {
                        layer.borderWidth = 0
                        layer.borderColor = nil
                    }
                }
            }
            if activeBoxes > boxCount {
                for i in boxCount..<activeBoxes { boxLayers[i].isHidden = true }
            }
            activeBoxes = boxCount
        }

        // 2. Bare CALayers sharing pre-rendered cached CGImage bitmaps (icons & tiles).
        let imageCount = layout.images.count
        while imageLayers.count < imageCount {
            let layer = CALayer()
            layer.actions = Self.disabledActions
            layer.contentsGravity = .resizeAspect
            container.layer.addSublayer(layer)
            imageLayers.append(layer)
            imageRefs.append(nil)
            imageFrames.append(.zero)
            imageOpacities.append(1)
        }
        for i in 0..<imageCount {
            let item = layout.images[i]
            let layer = imageLayers[i]
            if i >= activeImages { layer.isHidden = false }
            let targetFrame = item.frame.offsetBy(dx: offset.x, dy: offset.y)
            if imageFrames[i] != targetFrame {
                imageFrames[i] = targetFrame
                layer.frame = targetFrame
            }
            if imageRefs[i] !== item.image {
                imageRefs[i] = item.image
                layer.contents = item.image
                if layer.contentsScale != item.scale { layer.contentsScale = item.scale }
            }
            if imageOpacities[i] != item.opacity {
                imageOpacities[i] = item.opacity
                layer.opacity = item.opacity
            }
        }
        if activeImages > imageCount {
            for i in imageCount..<activeImages {
                imageLayers[i].isHidden = true
            }
        }
        activeImages = imageCount

        // 3. Recycled UILabels (tight text backing stores + native .staticText accessibility).
        let labelCount = layout.labels.count
        while labels.count < labelCount {
            let label = UILabel()
            label.backgroundColor = .clear
            label.isOpaque = false
            label.isUserInteractionEnabled = false
            container.addSubview(label)
            labels.append(label)
            labelAlphas.append(1)
            labelIDs.append(nil)
        }
        for i in 0..<labelCount {
            let item = layout.labels[i]
            let label = labels[i]
            if i >= activeLabels { label.isHidden = false }
            let targetFrame = item.frame.offsetBy(dx: offset.x, dy: offset.y)
            if label.frame != targetFrame { label.frame = targetFrame }
            if label.text != item.text { label.text = item.text }
            if label.font !== item.font { label.font = item.font }
            if label.textColor !== item.color { label.textColor = item.color }
            if label.numberOfLines != item.lines { label.numberOfLines = item.lines }
            if label.textAlignment != item.alignment { label.textAlignment = item.alignment }
            if label.lineBreakMode != item.lineBreakMode { label.lineBreakMode = item.lineBreakMode }
            if labelAlphas[i] != item.opacity {
                labelAlphas[i] = item.opacity
                label.alpha = CGFloat(item.opacity)
            }
            if labelIDs[i] != item.identifier {
                labelIDs[i] = item.identifier
                label.accessibilityIdentifier = item.identifier
            }
        }
        if activeLabels > labelCount {
            for i in labelCount..<activeLabels { labels[i].isHidden = true }
        }
        activeLabels = labelCount
    }

    private static let disabledActions: [String: any CAAction] = [
        "position": NSNull(),
        "bounds": NSNull(),
        "frame": NSNull(),
        "contents": NSNull(),
        "contentsScale": NSNull(),
        "hidden": NSNull(),
        "opacity": NSNull(),
        "backgroundColor": NSNull(),
        "borderColor": NSNull(),
        "borderWidth": NSNull(),
        "cornerRadius": NSNull(),
    ]
}

/// Row chrome applied to both fast UIKit cells and SwiftUI fallback cells.
struct MoonCellChrome {
    let insets: UIEdgeInsets
    let customInsets: UIEdgeInsets?
    let accessory: UITableViewCell.AccessoryType
    let rowBackground: UIColor?
    let hidesSeparator: Bool
    let selectable: Bool
}

/// Pure-UIKit cell backed by recycled `UILabel`s + bare `CALayer`s.
@MainActor
final class MoonFastCell: UITableViewCell {
    static let reuseID = "MoonFastCell"

    private lazy var pool = MoonLayerPool(container: contentView)
    private(set) var appliedDigest = 0
    private(set) var appliedWidthKey = 0
    private(set) var appliedTraitKey: MoonRenderCache.TraitKey?
    private var hasCustomBackground = false
    private var hasHiddenSeparator = false

    override init(style: UITableViewCell.CellStyle, reuseIdentifier: String?) {
        super.init(style: style, reuseIdentifier: reuseIdentifier)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func configure(
        layout: RowLayout, digest: Int, widthKey: Int,
        traitKey: MoonRenderCache.TraitKey, chrome: MoonCellChrome
    ) {
        if accessoryType != chrome.accessory { accessoryType = chrome.accessory }
        let targetSelection: UITableViewCell.SelectionStyle = chrome.selectable ? .default : .none
        if selectionStyle != targetSelection { selectionStyle = targetSelection }

        if let rowBackground = chrome.rowBackground {
            var bg = UIBackgroundConfiguration.clear()
            bg.backgroundColor = rowBackground
            backgroundConfiguration = bg
            hasCustomBackground = true
        } else if hasCustomBackground {
            backgroundConfiguration = nil
            hasCustomBackground = false
        }

        if chrome.hidesSeparator {
            if !hasHiddenSeparator {
                separatorInset = UIEdgeInsets(top: 0, left: 10_000, bottom: 0, right: 0)
                hasHiddenSeparator = true
            }
        } else if hasHiddenSeparator {
            separatorInset = UIEdgeInsets(top: 0, left: chrome.insets.left, bottom: 0, right: 0)
            hasHiddenSeparator = false
        }

        if appliedDigest == digest && appliedWidthKey == widthKey && appliedTraitKey == traitKey {
            return
        }
        appliedDigest = digest
        appliedWidthKey = widthKey
        appliedTraitKey = traitKey
        pool.apply(layout, offset: CGPoint(x: chrome.insets.left, y: chrome.insets.top))
    }
}

/// Lightweight UIKit section header backed by `MoonLayerPool` for non-interactive headers.
@MainActor
final class MoonSectionHeaderView: UITableViewHeaderFooterView {
    static let reuseID = "MoonSectionHeaderView"

    private lazy var pool = MoonLayerPool(container: contentView)
    private var appliedDigest = 0
    private var appliedWidthKey = 0
    private var appliedTraitKey: MoonRenderCache.TraitKey?

    func configure(
        layout: RowLayout, digest: Int, widthKey: Int, traitKey: MoonRenderCache.TraitKey,
        insets: UIEdgeInsets
    ) {
        if appliedDigest == digest && appliedWidthKey == widthKey && appliedTraitKey == traitKey {
            return
        }
        appliedDigest = digest
        appliedWidthKey = widthKey
        appliedTraitKey = traitKey
        pool.apply(layout, offset: CGPoint(x: insets.left, y: insets.top))
    }
}

/// Environment bundle passed into SwiftUI fallback cells/headers.
struct MoonHostEnvironment {
    let workspace: Workspace
    let tracker: (any ElementTracker)?
    let nativeViews: NativeViews
    let imageHosts: Set<String>
    let pushRoute: MoonRoutePusher?
}

/// SwiftUI fallback cell for rows containing interactive controls, timers,
/// symbol effects, glass, overlays, or inspector tracking.
@MainActor
final class MoonHostedCell: UITableViewCell {
    static let reuseID = "MoonHostedCell"

    private(set) var appliedDigest = 0
    private var appliedGeneration = -1

    func configure(node: Node, scope: Scope, generation: Int, env: MoonHostEnvironment, chrome: MoonCellChrome) {
        let targetSelection: UITableViewCell.SelectionStyle = chrome.selectable ? .default : .none
        if selectionStyle != targetSelection { selectionStyle = targetSelection }
        if accessoryType != chrome.accessory { accessoryType = chrome.accessory }

        if let rowBackground = chrome.rowBackground {
            var bg = UIBackgroundConfiguration.clear()
            bg.backgroundColor = rowBackground
            backgroundConfiguration = bg
        } else if backgroundConfiguration != nil {
            backgroundConfiguration = nil
        }

        if chrome.hidesSeparator {
            separatorInset = UIEdgeInsets(top: 0, left: 10_000, bottom: 0, right: 0)
        } else if separatorInset.left >= 10_000 {
            separatorInset = UIEdgeInsets(top: 0, left: 16, bottom: 0, right: 0)
        }

        guard appliedDigest != node.digest || appliedGeneration != generation else { return }
        appliedDigest = node.digest
        appliedGeneration = generation

        let root = HostedRowContent(node: node, scope: scope, env: env)
        var config = UIHostingConfiguration { root }
        if let insets = chrome.customInsets {
            config = config.margins(.top, insets.top)
                .margins(.bottom, insets.bottom)
                .margins(.leading, insets.left)
                .margins(.trailing, insets.right)
        }
        contentConfiguration = config
    }
}

/// SwiftUI fallback header for interactive section headers (folding, menus, rotations).
@MainActor
final class MoonHostedHeaderView: UITableViewHeaderFooterView {
    static let reuseID = "MoonHostedHeaderView"

    private var appliedDigest = 0
    private var appliedGeneration = -1

    func configure(node: Node, scope: Scope, generation: Int, env: MoonHostEnvironment) {
        guard appliedDigest != node.digest || appliedGeneration != generation else { return }
        appliedDigest = node.digest
        appliedGeneration = generation

        let root = NodeView(node: node, scope: scope)
            .equatable()
            .font(.footnote.weight(.medium))
            .foregroundStyle(.secondary)
            .environment(env.workspace)
            .environment(\.elementTracker, env.tracker)
            .environment(\.nativeViews, env.nativeViews)
            .environment(\.imageHosts, env.imageHosts)
            .environment(\.moonPushRoute, env.pushRoute)
        contentConfiguration = UIHostingConfiguration { root }
            .margins(.top, 10)
            .margins(.bottom, 8)
    }
}

private struct HostedRowContent: View {
    let node: Node
    let scope: Scope
    let env: MoonHostEnvironment

    var body: some View {
        // Unwrap outer `ui.link` so UIKit table selection handles navigation and
        // disclosure chevron while preserving any overlay decoration on the link.
        Group {
            if node.kind == .link {
                let inner: AnyView = if node.children.isEmpty {
                    if let icon = node.string("icon") {
                        AnyView(Label(node.string("text") ?? "", systemImage: Icons.symbol(or: icon, default: "questionmark")))
                    } else {
                        AnyView(Text(verbatim: node.string("text") ?? ""))
                    }
                } else {
                    AnyView(
                        VStack(alignment: .leading, spacing: 0) {
                            ForEach(Identified.of(node.children)) { child in
                                NodeView(node: child.node, scope: scope.child(child.id)).equatable()
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    )
                }
                if node.props["overlay"] != nil {
                    inner.modifier(Decorations(node: node, scope: scope) { msg in
                        env.workspace.send(msg, to: node.string("to") ?? scope.mod)
                    })
                } else {
                    inner
                }
            } else {
                NodeView(node: node, scope: scope).equatable()
            }
        }
        .environment(env.workspace)
        .environment(\.elementTracker, env.tracker)
        .environment(\.nativeViews, env.nativeViews)
        .environment(\.imageHosts, env.imageHosts)
        .environment(\.moonPushRoute, env.pushRoute)
    }
}
#endif
